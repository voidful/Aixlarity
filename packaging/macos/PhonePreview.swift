// Compiled only in the local test bundle. The page never gets a device code,
// a confirmation token or access to the relay. All dialogs belong to AppKit.
import Cocoa

final class PhonePreview: NSObject {
  private let send: ([String: String]) -> Bool
  private let buttons = NSMapTable<NSButton, Screen>.weakToWeakObjects()
  private weak var owner: Screen?
  private weak var confirmation: NSWindow?
  private var path: String?
  private var reference = ""
  private enum Phase { case off, entering, checking, confirming, starting, linked, ending }
  private var phase: Phase = .off { didSet { update() } }

  init(send: @escaping ([String: String]) -> Bool) {
    self.send = send
  }

  static func project(in url: URL) -> String? {
    // Decode the same way as URLSearchParams in the page. A literal
    // plus in a path is encoded as %2B, a literal ampersand as %26.
    let items = (url.fragment(percentEncoded: true) ?? "").split(separator: "&")
    let values = items.compactMap { item -> String? in
      let pair = item.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
      guard String(pair[0]).removingPercentEncoding == "project" else { return nil }
      return pair.count == 2 ? String(pair[1]) : ""
    }
    guard values.count == 1,
      let project = values[0].replacingOccurrences(of: "+", with: " ").removingPercentEncoding,
      project.hasPrefix("/"), project.utf8.count <= 4096,
      project.rangeOfCharacter(from: .controlCharacters) == nil
    else { return nil }
    return project
  }

  func install(on screen: Screen) {
    let button = NSButton(title: "", target: self, action: #selector(open(_:)))
    button.image = NSImage(systemSymbolName: "iphone", accessibilityDescription: nil)
    button.imagePosition = .imageLeading
    button.bezelStyle = .accessoryBarAction
    button.controlSize = .small
    let accessory = NSTitlebarAccessoryViewController()
    accessory.layoutAttribute = .right
    accessory.view = NSView(frame: NSRect(x: 0, y: 0, width: 132, height: 24))
    button.frame = NSRect(x: 0, y: 1, width: 120, height: 22)
    accessory.view.addSubview(button)
    screen.window.addTitlebarAccessoryViewController(accessory)
    buttons.setObject(screen, forKey: button)
    update()
  }

  private func update() {
    let status: String
    switch phase {
    case .off: status = label("Link phone")
    case .linked: status = label("Phone") + " · " + reference
    case .ending: status = label("Disconnecting…")
    default: status = label("Pairing…")
    }
    for case let button as NSButton in buttons.keyEnumerator() {
      button.title = status
      button.isEnabled = [.off, .linked, .checking].contains(phase)
      button.toolTip = path ?? label("Send goals from your phone")
      button.contentTintColor = phase == .linked ? .systemTeal : .labelColor
    }
  }

  private func label(_ name: String) -> String {
    NSLocalizedString(name, comment: "Phone pairing in the local preview")
  }

  private func info(_ message: String, on screen: Screen?) {
    guard let window = screen?.window, window.attachedSheet == nil else { return }
    let alert = NSAlert()
    alert.messageText = label("Send goals from your phone")
    alert.informativeText = label(message)
    alert.beginSheetModal(for: window)
  }

  func reset() {
    let sheet = confirmation
    confirmation = nil
    owner = nil
    path = nil
    reference = ""
    phase = .off
    if let sheet { sheet.sheetParent?.endSheet(sheet, returnCode: .cancel) }
  }

  func closing(_ screen: Screen) {
    if owner === screen { disconnect() }
  }

  private func disconnect() {
    guard phase != .ending, phase != .off else { return }
    if phase == .entering { return reset() }
    phase = .ending
    if !send(["phone": "end"]) { reset() }
  }

  @objc private func open(_ sender: NSButton) {
    guard let screen = buttons.object(forKey: sender), screen.window.attachedSheet == nil else {
      return
    }
    let alert = NSAlert()
    if let project = path, phase == .linked || phase == .checking {
      alert.messageText = label("Disconnect this phone?")
      alert.informativeText =
        project + "\n\n" + label("New requests will stop. Existing goals stay on this Mac.")
      alert.addButton(withTitle: label("Disconnect phone"))
      alert.addButton(withTitle: label("Cancel")).keyEquivalent = "\u{1b}"
      alert.beginSheetModal(for: screen.window) { [weak self] answer in
        if answer == .alertFirstButtonReturn && self?.path == project { self?.disconnect() }
      }
      return
    }
    guard phase == .off else { return }
    guard let project = screen.phoneProject else {
      return info("Open a trusted project before linking a phone.", on: screen)
    }
    owner = screen
    path = project
    phase = .entering
    alert.messageText = label("Link phone to this project")
    alert.informativeText =
      project + "\n\n"
      + label(
        "Local preview only. In Devices, tap Link desktop and turn on Allow requests. Paste the complete code below. You will review the account before granting access."
      )
    let code = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 340, height: 28))
    code.placeholderString = label("Complete pairing code")
    code.setAccessibilityLabel(code.placeholderString)
    alert.accessoryView = code
    alert.addButton(withTitle: label("Check pairing"))
    alert.addButton(withTitle: label("Cancel")).keyEquivalent = "\u{1b}"
    alert.window.initialFirstResponder = code
    alert.beginSheetModal(for: screen.window) { [weak self, weak screen] answer in
      defer { code.stringValue = "" }
      guard let self, self.phase == .entering else { return }
      guard answer == .alertFirstButtonReturn, screen?.phoneProject == project,
        self.owner === screen
      else { return self.reset() }
      let secret = code.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      guard
        secret.range(of: #"^[A-Za-z2-9]{10}\.[A-Za-z0-9_-]{22}$"#, options: .regularExpression)
          != nil
      else {
        self.reset()
        return self.info("Check the complete code and try again.", on: screen)
      }
      self.phase = .checking
      if !self.send(["phone": "begin", "project": project, "code": secret]) { self.reset() }
    }
  }

  func receive(_ event: [String: Any]) {
    guard let kind = event["phone"] as? String else { return }
    let screen = owner
    if kind == "confirm" {
      guard phase == .checking, let screen, let project = path, screen.phoneProject == project,
        screen.window.attachedSheet == nil, event["project"] as? String == project,
        let account = event["account"] as? String,
        let agents = event["tools"] as? [String], !agents.isEmpty,
        let ref = event["reference"] as? String,
        ref.range(of: #"^[A-F0-9]{6}$"#, options: .regularExpression) != nil,
        let token = event["confirmation"] as? String
      else { return disconnect() }
      reference = ref
      let alert = NSAlert()
      alert.messageText = label("Allow requests from this account?")
      alert.informativeText = [
        account, project, label("Phone link reference") + " · " + ref,
        agents.joined(separator: ", "), "",
        label(
          "Check that the account matches your phone. Requests are encrypted in transit. One listed client or local model receives each request and may send project content to its provider. No API billing. You approve sensitive operations and apply changes on this Mac."
        ),
      ].joined(separator: "\n")
      // Return or an extra paste never grants project permission.
      alert.addButton(withTitle: label("Cancel")).keyEquivalent = "\u{1b}"
      alert.addButton(withTitle: label("Allow this project")).keyEquivalent = ""
      phase = .confirming
      confirmation = alert.window
      alert.beginSheetModal(for: screen.window) { [weak self, weak screen] answer in
        guard let self, self.phase == .confirming else { return }
        self.confirmation = nil
        guard answer == .alertSecondButtonReturn, self.owner === screen,
          screen?.phoneProject == project
        else { return self.disconnect() }
        self.phase = .starting
        if !self.send(["phone": "allow", "confirmation": token]) { self.reset() }
      }
    } else if kind == "linked" {
      if phase == .starting { phase = .linked }
    } else {
      reset()
      switch kind {
      case "ended": break
      case "notReady":
        info(
          "Check project trust, available AI clients, the sandbox and free disk space.", on: screen)
      case "expired": info("Confirmation expired. Get a new code on your phone.", on: screen)
      case "checkUnlink":
        info("Remove this link on the phone. The Mac could not confirm disconnection.", on: screen)
      case "disconnected": info("The phone link has ended.", on: screen)
      default:
        info(
          "Check that the local test relay is running and get a new code on your phone.", on: screen
        )
      }
    }
  }
}
