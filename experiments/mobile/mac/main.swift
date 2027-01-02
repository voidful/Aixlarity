// Compile with packaging/macos/PhonePreview.swift. Only test-owned AppKit
// windows are used. No system events, keychain, pasteboard or real relay.
import Cocoa

final class Screen {
  var phoneProject: String?
  let window = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 880, height: 590),
    styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
  init(_ project: String) {
    phoneProject = project
    window.alphaValue = 0
    window.ignoresMouseEvents = true
    window.animationBehavior = .none
  }
  var link: NSButton {
    window.titlebarAccessoryViewControllers[0].view.subviews[0] as! NSButton
  }
}

private func find<T: NSView>(_ type: T.Type, in view: NSView) -> [T] {
  (view as? T).map { [$0] } ?? view.subviews.flatMap { find(type, in: $0) }
}
func waitFor(_ description: String, _ ready: () -> Bool) {
  let deadline = Date().addingTimeInterval(4)
  while !ready() {
    precondition(Date() < deadline, "Timed out waiting for \(description)")
    RunLoop.current.run(until: Date().addingTimeInterval(0.03))
  }
}

_ = NSApplication.shared
NSApp.setActivationPolicy(.accessory)
NSApp.finishLaunching()
let folder = "/tmp/測試 team & notes+1"
let url = "http://127.0.0.1:4000/#project=/tmp/%E6%B8%AC%E8%A9%A6%20team+%26+notes%2B1"
precondition(PhonePreview.project(in: URL(string: url)!) == folder)
for suffix in ["&project=/elsewhere", "&pro%6Aect=%2F", "%0A", "&project"] {
  precondition(PhonePreview.project(in: URL(string: url + suffix)!) == nil)
}
var sent = [[String: String]]()
let screen = Screen(folder)
let other = Screen("/tmp/other")
let phone = PhonePreview {
  sent.append($0)
  return true
}
phone.install(on: screen)
phone.install(on: other)
let parent = screen.window
func sheet() -> NSWindow {
  waitFor("sheet") { parent.attachedSheet != nil }
  let window = parent.attachedSheet!
  window.alphaValue = 0
  window.ignoresMouseEvents = true
  return window
}
func dismiss(_ dialog: NSWindow, _ answer: NSApplication.ModalResponse) {
  parent.endSheet(dialog, returnCode: answer)
  waitFor("closing sheet") { parent.attachedSheet == nil }
}
func check(_ token: String) -> NSWindow {
  let before = sent.count
  screen.link.performClick(nil)
  let dialog = sheet()
  let code = find(NSSecureTextField.self, in: dialog.contentView!).first!
  precondition(!other.link.isEnabled && !screen.link.isEnabled)
  code.stringValue = "ABCDE23456." + String(repeating: "A", count: 22)
  dismiss(dialog, .alertFirstButtonReturn)
  waitFor("begin") { sent.count > before }
  precondition(code.stringValue.isEmpty)
  let begin = sent.last!
  precondition(begin["phone"] == "begin" && begin["project"] == folder)
  precondition(begin["code"]?.count == 33 && begin.count == 3)
  phone.receive([
    "phone": "confirm", "confirmation": token, "project": folder,
    "tools": ["ollama", "codex"], "account": "#test-only", "reference": "A24D14",
  ])
  let permission = sheet()
  let labels = find(NSTextField.self, in: permission.contentView!).map(\.stringValue).joined()
  for text in ["#test-only", folder, "ollama", "codex", "A24D14"] {
    precondition(labels.contains(text))
  }
  precondition(!labels.contains(token) && !labels.contains(begin["code"]!))
  let allow = find(NSButton.self, in: permission.contentView!).first {
    $0.title == "Allow this project"
  }!
  precondition(allow.keyEquivalent.isEmpty, "Return must never approve a project")
  precondition(sent.count == before + 1)
  return permission
}

dismiss(check("first-test"), .alertFirstButtonReturn)
waitFor("cancel") { sent.last?["phone"] == "end" }
phone.receive(["phone": "ended"])
let changed = check("moved-test")
screen.phoneProject = "/tmp/other"
dismiss(changed, .alertSecondButtonReturn)
waitFor("project switch") { sent.last?["phone"] == "end" }
phone.receive(["phone": "ended"])
screen.phoneProject = folder
let expired = check("expired-test")
phone.reset()
waitFor("stale sheet gone") { parent.attachedSheet != expired }
precondition(!sent.contains { $0["phone"] == "allow" })
dismiss(check("approved-test"), .alertSecondButtonReturn)
waitFor("explicit approval") { sent.last?["phone"] == "allow" }
precondition(sent.last! == ["phone": "allow", "confirmation": "approved-test"])
phone.receive(["phone": "linked"])
precondition(screen.link.title.contains("A24D14"))
phone.closing(other)
precondition(sent.last?["phone"] == "allow" && screen.link.isEnabled)
phone.closing(screen)
precondition(sent.last?["phone"] == "end")
phone.receive(["phone": "ended"])
precondition(screen.link.isEnabled && other.link.isEnabled)
precondition(sent.filter { $0["phone"] == "allow" }.count == 1)
print("PASS · private pairing, cancellation, project switch, expiry, approval and close")
