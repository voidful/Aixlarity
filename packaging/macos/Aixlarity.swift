// The window of Aixlarity on macOS.
//
// The screen is the page of `aixlarity ui`, shown by the system's own WebKit. This
// program adds only what a page cannot have: an icon in the Dock, menus, the system's
// dialog for folders, and a question before it ends agents that are at work.
//
// Everything else is done by `aixlarity app --shell`, which it starts and talks with
// through pipes. `crates/aixlarity-cli/src/desktop.rs` says what they say.

import Cocoa
import UniformTypeIdentifiers
import WebKit

/// The program behind the windows.
final class Engine {
	private let process = Process()
	private let questions = Pipe()
	private let answers = Pipe()
	private var heard = Data()
	private var waiting: [(URL) -> Void] = []
	private(set) var isBusy = false
	/// When it has ended, asked or not.
	var ended: () -> Void

	init(ended: @escaping () -> Void) throws {
		self.ended = ended
		// Not beside this program: to the file system, "aixlarity" is the same name.
		process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/aixlarity")
		process.arguments = ["app", "--shell"]
		#if AIXLARITY_LOCAL_PREVIEW
		var env = ProcessInfo.processInfo.environment
		env["AIXLARITY_PHONE_PREVIEW_PORT"] = "61979"
		process.environment = env
		#endif
		process.standardInput = questions
		process.standardOutput = answers
		process.terminationHandler = { _ in
			DispatchQueue.main.async { self.ended() }
		}
		answers.fileHandleForReading.readabilityHandler = { handle in
			let data = handle.availableData
			if data.isEmpty {
				handle.readabilityHandler = nil
			}
			DispatchQueue.main.async { self.hear(data) }
		}
		try process.run()
	}

	/// A link opens one window, once.
	func link(_ use: @escaping (URL) -> Void) {
		waiting.append(use)
		try? questions.fileHandleForWriting.write(contentsOf: Data("link\n".utf8))
	}

	/// Agents get a moment to save what they know. They can go on later.
	func end(_ then: @escaping () -> Void) {
		ended = then
		guard process.isRunning else { return then() }
		try? questions.fileHandleForWriting.close()
	}

	#if AIXLARITY_LOCAL_PREVIEW
	var phoneEvent: (([String: Any]) -> Void)?
	func sendPhone(_ request: [String: String]) throws {
		var data = try JSONSerialization.data(withJSONObject: request)
		data.append(10)
		defer { data.resetBytes(in: 0..<data.count) }
		try questions.fileHandleForWriting.write(contentsOf: data)
	}
	#endif

	private func hear(_ data: Data) {
		heard += data
		while let end = heard.firstIndex(of: UInt8(ascii: "\n")) {
			let line = heard[heard.startIndex..<end]
			heard = Data(heard[heard.index(after: end)...])
			let news = try? JSONSerialization.jsonObject(with: line) as? [String: Any]
			if let link = (news?["link"] as? String).flatMap(URL.init), !waiting.isEmpty {
				waiting.removeFirst()(link)
			}
			#if AIXLARITY_LOCAL_PREVIEW
			if let news, news["phone"] != nil { phoneEvent?(news) }
			#endif
			isBusy = news?["busy"] as? Bool ?? isBusy
		}
	}
}

/// A key that the page has no use for would make the system beep.
final class QuietWindow: NSWindow {
	override func keyDown(with event: NSEvent) {}
}

/// One window with one page.
final class Screen: NSObject, NSWindowDelegate, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
	let window: NSWindow
	let page: WKWebView
	private unowned let app: Aixlarity
	private var title: NSKeyValueObservation?
	private var helperPort: Int?
	/// The page puts a dot before its title while somebody waits for the user.
	private(set) var needsUser = false

	init(app: Aixlarity) {
		self.app = app
		let settings = WKWebViewConfiguration()
		settings.preferences.tabFocusesLinks = true
		page = WKWebView(frame: .zero, configuration: settings)
		let size = NSRect(x: 0, y: 0, width: 1280, height: 820)
		window = QuietWindow(contentRect: size, styleMask: [.titled, .closable, .miniaturizable, .resizable],
			backing: .buffered, defer: false)
		super.init()
		settings.userContentController.add(self, name: "chooseFolder")
		settings.userContentController.add(self, name: "saveReport")
		page.navigationDelegate = self
		page.uiDelegate = self
		page.allowsMagnification = false
		// `--paper` in `style.css`, so that nothing flashes before the page is there.
		let paper = NSColor(name: nil) { look in
			look.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
				? NSColor(srgbRed: 13 / 255, green: 24 / 255, blue: 38 / 255, alpha: 1)
				: NSColor(srgbRed: 246 / 255, green: 249 / 255, blue: 251 / 255, alpha: 1)
		}
		page.underPageBackgroundColor = paper
		window.backgroundColor = paper
		window.title = "Aixlarity"
		window.contentView = page
		window.contentMinSize = NSSize(width: 480, height: 400)
		window.isReleasedWhenClosed = false
		window.delegate = self
		#if AIXLARITY_LOCAL_PREVIEW
		app.phone.install(on: self)
		#endif
		title = page.observe(\.title) { [unowned self] page, _ in
			let title = page.title ?? ""
			needsUser = title.hasPrefix("● ")
			window.title = title.isEmpty ? "Aixlarity" : needsUser ? String(title.dropFirst(2)) : title
			self.app.count()
		}
	}

	/// `project`: a folder. Without one, the page asks for it.
	func open(_ project: String? = nil) {
		load(project.map { "&project=" + Screen.encode($0) } ?? "")
	}

	private func load(_ place: String) {
		app.engine?.link { [weak self] link in
			if link.scheme == "http", link.host == "127.0.0.1", let port = link.port,
				let address = URL(string: link.absoluteString + place) {
				self?.helperPort = port
				self?.page.load(URLRequest(url: address))
			}
		}
	}

	/// Show another project in this window.
	func go(to project: String) {
		page.evaluateJavaScript("location.hash = 'project=\(Screen.encode(project))'")
	}

	private static func encode(_ text: String) -> String {
		let plain = CharacterSet(charactersIn: "/-_.~").union(.alphanumerics.intersection(CharacterSet(charactersIn: "\u{0}"..."\u{7f}")))
		return text.addingPercentEncoding(withAllowedCharacters: plain) ?? ""
	}

	// ---- what the page asks for ----

	func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
		let frame = message.frameInfo
		let origin = frame.securityOrigin
		guard message.webView === page, frame.isMainFrame, origin.host == "127.0.0.1",
			origin.protocol == "http", origin.port == helperPort, window.attachedSheet == nil else { return }
		switch message.name {
		case "chooseFolder": app.chooseFolder(for: self)
		case "saveReport": saveReport(message.body)
		default: break
		}
	}

	/// WKWebView cannot use the browser's blob download here. The page may
	/// suggest a record ID, but only a person using the save panel picks a path.
	private func saveReport(_ body: Any) {
		guard let report = body as? [String: String],
			let name = report["id"], let id = UUID(uuidString: name),
			let format = report["format"], ["json", "md"].contains(format),
			let type = UTType(filenameExtension: format),
			let contents = report["contents"], !contents.isEmpty,
			contents.utf8.count <= 2 * 1024 * 1024 else { return }
		let panel = NSSavePanel()
		panel.allowedContentTypes = [type]
		panel.allowsOtherFileTypes = false
		panel.nameFieldStringValue = "aixlarity-\(id.uuidString.lowercased()).\(format)"
		panel.beginSheetModal(for: window) { answer in
			guard answer == .OK, let url = panel.url, url.isFileURL else { return }
			do {
				try Data(contents.utf8).write(to: url, options: .atomic)
			} catch {
				NSAlert(error: error).runModal()
			}
		}
	}

	/// Only our own page belongs into this window. Everything else is the browser's.
	func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
		guard let address = action.request.url else { return decisionHandler(.cancel) }
		if action.targetFrame?.isMainFrame == true, address.scheme == "http", address.host == "127.0.0.1",
			let port = helperPort, address.port == port {
			return decisionHandler(.allow)
		}
		decisionHandler(.cancel)
		if ["https", "http"].contains(address.scheme) {
			NSWorkspace.shared.open(address)
		}
	}

	/// The system may end a page that nobody looks at. Its key is gone with it, so it
	/// comes back with a new link, at the same place.
	func webViewWebContentProcessDidTerminate(_ page: WKWebView) {
		let place = page.url?.fragment(percentEncoded: true) ?? ""
		load(place.isEmpty ? "" : "&" + place)
	}

	/// Agents go on without a window. The last one only hides then, because its page is
	/// what notices that somebody waits for the user.
	func windowShouldClose(_: NSWindow) -> Bool {
		guard app.isLast(self), app.engine?.isBusy == true else { return true }
		#if AIXLARITY_LOCAL_PREVIEW
		// Closing the last window while work continues still ends the grant.
		app.phone.closing(self)
		#endif
		window.orderOut(nil)
		return false
	}

	#if AIXLARITY_LOCAL_PREVIEW
	var phoneProject: String? {
		guard let url = page.url, url.host == "127.0.0.1", url.scheme == "http",
			let helperPort, url.port == helperPort else { return nil }
		return PhonePreview.project(in: url)
	}
	#endif

	func windowWillClose(_: Notification) {
		#if AIXLARITY_LOCAL_PREVIEW
		app.phone.closing(self)
		#endif
		page.configuration.userContentController.removeAllScriptMessageHandlers()
		app.forget(self)
	}
}

final class Aixlarity: NSObject, NSApplicationDelegate, NSMenuItemValidation {
	private(set) var engine: Engine?
	private var screens: [Screen] = []
	#if AIXLARITY_LOCAL_PREVIEW
	lazy var phone = PhonePreview { [weak self] message in
		guard let engine = self?.engine else { return false }
		do { try engine.sendPhone(message); return true } catch { return false }
	}
	#endif

	/// Folders that somebody drops on the icon come before "did finish".
	func applicationWillFinishLaunching(_: Notification) {
		NSApp.mainMenu = menu()
		start()
	}

	func applicationDidFinishLaunching(_: Notification) {
		if Trial.picture != nil {
			return Trial(self).begin()
		}
		if screens.isEmpty {
			newWindow(nil)
		}
		NSApp.activate(ignoringOtherApps: true)
	}

	private func start() {
		do {
			engine = try Engine { [unowned self] in stopped(NSLocalizedString("The program behind this window has ended.", comment: "")) }
			#if AIXLARITY_LOCAL_PREVIEW
			engine?.phoneEvent = { [weak self] event in self?.phone.receive(event) }
			#endif
		} catch {
			stopped(error.localizedDescription)
		}
	}

	private func stopped(_ why: String) {
		engine = nil
		#if AIXLARITY_LOCAL_PREVIEW
		phone.reset()
		#endif
		if Trial.picture != nil {
			Trial.end(why)
		}
		let question = NSAlert()
		question.messageText = NSLocalizedString("Aixlarity has stopped", comment: "")
		question.informativeText = why + "\n" + NSLocalizedString("You can resume your goals after restarting.", comment: "")
		question.addButton(withTitle: NSLocalizedString("Start Again", comment: ""))
		question.addButton(withTitle: NSLocalizedString("Quit", comment: ""))
		guard question.runModal() == .alertFirstButtonReturn else { return NSApp.terminate(nil) }
		start()
		screens.forEach { $0.webViewWebContentProcessDidTerminate($0.page) }
	}

	// ---- windows ----

	private var front: Screen? {
		screens.first { $0.window.isKeyWindow } ?? screens.last
	}

	func isLast(_ screen: Screen) -> Bool {
		screens.count == 1 && screens[0] === screen
	}

	@discardableResult
	func screen() -> Screen {
		let screen = Screen(app: self)
		if let last = screens.last?.window {
			screen.window.setFrame(last.frame, display: false)
			screen.window.cascadeTopLeft(from: NSPoint(x: last.frame.minX + 24, y: last.frame.maxY - 24))
		} else if !screen.window.setFrameUsingName("screen") {
			screen.window.center()
		}
		if screens.isEmpty {
			screen.window.setFrameAutosaveName("screen")
		}
		screens.append(screen)
		return screen
	}

	@objc func newWindow(_: Any?) {
		let screen = screen()
		screen.open()
		screen.window.makeKeyAndOrderFront(nil)
	}

	func forget(_ screen: Screen) {
		screens.removeAll { $0 === screen }
		count()
	}

	@objc func openProject(_: Any?) {
		chooseFolder(for: front)
	}

	func chooseFolder(for screen: Screen?) {
		let dialog = NSOpenPanel()
		dialog.canChooseFiles = false
		dialog.canChooseDirectories = true
		dialog.canCreateDirectories = true
		dialog.message = NSLocalizedString("Choose a project folder. You can set up Git after opening it.", comment: "")
		dialog.prompt = NSLocalizedString("Open", comment: "")
		if dialog.runModal() == .OK, let folder = dialog.url {
			show(folder.path, in: screen)
		}
	}

	private func show(_ project: String, in screen: Screen?) {
		if let screen, screen.page.url != nil {
			screen.go(to: project)
			screen.window.makeKeyAndOrderFront(nil)
		} else {
			let screen = self.screen()
			screen.open(project)
			screen.window.makeKeyAndOrderFront(nil)
		}
	}

	/// A folder on the icon in the Dock.
	func application(_: NSApplication, open folders: [URL]) {
		folders.filter(\.isFileURL).forEach { show($0.path, in: nil) }
	}

	func applicationShouldHandleReopen(_: NSApplication, hasVisibleWindows: Bool) -> Bool {
		if let front, !hasVisibleWindows {
			front.window.makeKeyAndOrderFront(nil)
		} else if !hasVisibleWindows {
			newWindow(nil)
		}
		return true
	}

	/// The system asks as soon as none is in sight. One that only hides still counts.
	func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool {
		screens.isEmpty
	}

	/// Whether somebody waits for the user, also when no window is in sight.
	func count() {
		let needsUser = screens.contains(where: \.needsUser)
		if needsUser && NSApp.dockTile.badgeLabel == nil && !NSApp.isActive {
			NSApp.requestUserAttention(.informationalRequest)
		}
		NSApp.dockTile.badgeLabel = needsUser ? "!" : nil
	}

	// ---- the end ----

	func applicationShouldTerminate(_: NSApplication) -> NSApplication.TerminateReply {
		guard let engine else { return .terminateNow }
		if engine.isBusy {
			let question = NSAlert()
			question.messageText = NSLocalizedString("Agents are at work", comment: "")
			question.informativeText = NSLocalizedString("Quitting stops them. They can go on later from where they were.", comment: "")
			question.addButton(withTitle: NSLocalizedString("Quit", comment: ""))
			question.addButton(withTitle: NSLocalizedString("Cancel", comment: "")).keyEquivalent = "\u{1b}"
			if question.runModal() != .alertFirstButtonReturn {
				return .terminateCancel
			}
		}
		engine.end { NSApp.reply(toApplicationShouldTerminate: true) }
		return .terminateLater
	}

	// ---- menus ----

	private func menu() -> NSMenu {
		let bar = NSMenu()
		func add(_ title: String, _ items: [NSMenuItem]) -> NSMenu {
			let menu = NSMenu(title: title)
			items.forEach(menu.addItem)
			bar.addItem(withTitle: title, action: nil, keyEquivalent: "").submenu = menu
			return menu
		}
		func item(_ title: String, _ action: Selector, _ key: String = "", _ with: NSEvent.ModifierFlags = .command) -> NSMenuItem {
			let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
			item.keyEquivalentModifierMask = with
			return item
		}
		_ = add("Aixlarity", [
			item(NSLocalizedString("About Aixlarity", comment: ""), #selector(NSApplication.orderFrontStandardAboutPanel(_:))),
			.separator(),
			item(NSLocalizedString("Hide Aixlarity", comment: ""), #selector(NSApplication.hide(_:)), "h"),
			item(NSLocalizedString("Hide Others", comment: ""), #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
			item(NSLocalizedString("Show All", comment: ""), #selector(NSApplication.unhideAllApplications(_:))),
			.separator(),
			item(NSLocalizedString("Quit Aixlarity", comment: ""), #selector(NSApplication.terminate(_:)), "q"),
		])
		_ = add(NSLocalizedString("File", comment: ""), [
			item(NSLocalizedString("New Window", comment: ""), #selector(newWindow(_:)), "n"),
			item(NSLocalizedString("Open Project…", comment: ""), #selector(openProject(_:)), "o"),
			.separator(),
			item(NSLocalizedString("Close Window", comment: ""), #selector(NSWindow.performClose(_:)), "w"),
		])
		// Without these, a page gets no copy and paste.
		_ = add(NSLocalizedString("Edit", comment: ""), [
			item(NSLocalizedString("Undo", comment: ""), Selector(("undo:")), "z"),
			item(NSLocalizedString("Redo", comment: ""), Selector(("redo:")), "z", [.command, .shift]),
			.separator(),
			item(NSLocalizedString("Cut", comment: ""), #selector(NSText.cut(_:)), "x"),
			item(NSLocalizedString("Copy", comment: ""), #selector(NSText.copy(_:)), "c"),
			item(NSLocalizedString("Paste", comment: ""), #selector(NSText.paste(_:)), "v"),
			item(NSLocalizedString("Select All", comment: ""), #selector(NSText.selectAll(_:)), "a"),
		])
		_ = add(NSLocalizedString("View", comment: ""), [
			item(NSLocalizedString("Reload", comment: ""), #selector(reload(_:)), "r"),
			.separator(),
			item(NSLocalizedString("Actual Size", comment: ""), #selector(actualSize(_:)), "0"),
			item(NSLocalizedString("Zoom In", comment: ""), #selector(zoomIn(_:)), "+"),
			item(NSLocalizedString("Zoom Out", comment: ""), #selector(zoomOut(_:)), "-"),
			.separator(),
			item(NSLocalizedString("Enter Full Screen", comment: ""), #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]),
		])
		NSApp.windowsMenu = add(NSLocalizedString("Window", comment: ""), [
			item(NSLocalizedString("Minimize", comment: ""), #selector(NSWindow.performMiniaturize(_:)), "m"),
			item(NSLocalizedString("Zoom", comment: ""), #selector(NSWindow.performZoom(_:))),
			.separator(),
			item(NSLocalizedString("Bring All to Front", comment: ""), #selector(NSApplication.arrangeInFront(_:))),
		])
		return bar
	}

	func validateMenuItem(_ item: NSMenuItem) -> Bool {
		let forPage: [Selector?] = [#selector(reload(_:)), #selector(actualSize(_:)), #selector(zoomIn(_:)), #selector(zoomOut(_:))]
		return front != nil || !forPage.contains(item.action)
	}

	@objc func reload(_: Any?) {
		front?.page.reload()
	}

	@objc func actualSize(_: Any?) {
		front?.page.pageZoom = 1
	}

	@objc func zoomIn(_: Any?) {
		zoom(by: 1.1)
	}

	@objc func zoomOut(_: Any?) {
		zoom(by: 1 / 1.1)
	}

	private func zoom(by factor: CGFloat) {
		if let page = front?.page {
			page.pageZoom = min(3, max(0.5, page.pageZoom * factor))
		}
	}
}

/// `-try <picture>` shows that a finished app works, on a computer without a person:
/// it opens the demo out of sight, saves a picture of it, and ends with 0 or 1.
final class Trial {
	static let picture = UserDefaults.standard.string(forKey: "try")

	private let screen: Screen
	private let deadline = Date() + 120
	private var steps = [
		"(demo => !!demo && (demo.click(), true))(document.querySelector('[data-demo]'))",
		// A real dependency must be inspectable before returning to the
		// timeline. Also works when the last view was the list or team.
		"(button => !!button && (button.click(), true))(document.querySelector('[data-view=team]'))",
		"(button => !!button && (button.click(), true))(document.querySelector('.handoff .downstream'))",
		"!!document.querySelector('.dependents button') && (document.querySelector('[data-view=timeline]').click(), true)",
		// The areas of the demo. Its tickets are bars or, on a small screen, thin lines.
		"document.querySelectorAll('.sheet .band').length === 6",
	]

	init(_ app: Aixlarity) {
		screen = app.screen()
	}

	func begin() {
		// A page draws nothing while its window is hidden or covered, but one that
		// nobody can see through counts as well.
		screen.window.alphaValue = 0
		screen.window.ignoresMouseEvents = true
		screen.window.orderFrontRegardless()
		screen.open()
		look()
	}

	private func look() {
		guard Date() < deadline else { return explain() }
		screen.page.evaluateJavaScript(steps.first ?? "false") { done, _ in
			if done as? Bool == true {
				self.steps.removeFirst()
			}
			if self.steps.isEmpty {
				DispatchQueue.main.asyncAfter(deadline: .now() + 1, execute: self.shoot)
			} else {
				DispatchQueue.main.asyncAfter(deadline: .now() + 0.3, execute: self.look)
			}
		}
	}

	/// Whoever reads this has no screen to look at, only what is printed here.
	private func explain() {
		let state = "JSON.stringify({ hidden: document.hidden, wide: innerWidth, place: location.hash.replace(/enter=[^&]*/, ''), text: document.body.innerText.slice(0, 2000) })"
		let isShown = screen.window.occlusionState.contains(.visible)
		screen.page.evaluateJavaScript(state) { state, error in
			Trial.end("""
				The page did not get to: \(self.steps.first ?? "")
				Window can be seen: \(isShown). Page: \(state ?? error?.localizedDescription ?? "no answer")
				""")
		}
	}

	private func shoot() {
		screen.page.takeSnapshot(with: nil) { image, error in
			let bits = image?.tiffRepresentation.flatMap(NSBitmapImageRep.init)
			guard let png = bits?.representation(using: .png, properties: [:]) else {
				Trial.end(error?.localizedDescription ?? "No picture")
			}
			do {
				try png.write(to: URL(fileURLWithPath: Trial.picture!))
				Trial.end(nil)
			} catch {
				Trial.end(error.localizedDescription)
			}
		}
	}

	static func end(_ problem: String?) -> Never {
		print(problem ?? "The demo is open.")
		exit(problem == nil ? 0 : 1)
	}
}

// A program that has ended cannot be written to, and that must not end this one.
signal(SIGPIPE, SIG_IGN)
let app = NSApplication.shared
let aixlarity = Aixlarity()
app.delegate = aixlarity
app.setActivationPolicy(Trial.picture == nil ? .regular : .accessory)
app.run()
