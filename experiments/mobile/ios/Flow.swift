import XCTest

final class ComposerTests: XCTestCase {
  let app = XCUIApplication(bundleIdentifier: "ai.aixlarity.mobile.localpreview")
  func snapshot(_ name: String) {
    let image = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
    image.name = name
    image.lifetime = .keepAlways
    add(image)
  }
  func testEnglishLandscape() throws {
    continueAfterFailure = false
    app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
    app.launch()
    defer {
      XCUIDevice.shared.orientation = .portrait
      app.terminate()
    }
    let field = app.textFields.firstMatch
    XCTAssertTrue(field.waitForExistence(timeout: 12) || app.textViews.firstMatch.exists)
    snapshot("english")
    (field.exists ? field : app.textViews.firstMatch).tap()
    let button = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Write docs"))
      .firstMatch
    XCTAssertTrue(button.waitForExistence(timeout: 8))
    button.tap()
    sleep(1)
    XCUIDevice.shared.orientation = .landscapeLeft
    sleep(2)
    snapshot("landscape")
    let preview = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Preview"))
      .firstMatch
    XCTAssertTrue(preview.isHittable)
    preview.tap()
    sleep(1)
    snapshot("sheet")
  }
  func testOfflineDraft() throws {
    continueAfterFailure = false
    app.launchArguments = ["-AppleLanguages", "(zh-Hant)", "-AppleLocale", "zh_TW"]
    app.launch()
    XCTAssertTrue(
      app.textFields.firstMatch.waitForExistence(timeout: 12) || app.textViews.firstMatch.exists)
    snapshot("welcome")
    XCTAssertFalse(app.buttons["補上測試"].exists)
    (app.textFields.firstMatch.exists ? app.textFields.firstMatch : app.textViews.firstMatch).tap()
    if app.keyboards.buttons["Continue"].waitForExistence(timeout: 1) {
      app.keyboards.buttons["Continue"].tap()
    }
    let choose = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "補上測試")).firstMatch
    XCTAssertTrue(choose.waitForExistence(timeout: 3))
    choose.tap()
    sleep(1)
    if app.keyboards.buttons["Continue"].exists { app.keyboards.buttons["Continue"].tap() }
    sleep(1)
    snapshot("draft")
    XCTAssertFalse(app.buttons["免費註冊或登入"].isHittable)
    let preview = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "預覽")).firstMatch
    XCTAssertTrue(preview.isHittable)
    preview.tap()
    let cancel = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "繼續編輯")).firstMatch
    XCTAssertTrue(cancel.waitForExistence(timeout: 4))
    snapshot("preview")
    cancel.tap()
    sleep(1)
    snapshot("return")
    XCTAssertTrue(preview.waitForExistence(timeout: 4))
    preview.tap()
    let demo = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "離線試用")).firstMatch
    XCTAssertTrue(demo.waitForExistence(timeout: 3))
    demo.tap()
    sleep(1)
    snapshot("demo")
    app.terminate()
  }

  // The host creates a new simulator and a local, disposable subscription.
  // Pairing material never goes to the Mac clipboard or test output.
  #if targetEnvironment(simulator)
    private func control(_ text: String, kind: XCUIElement.ElementType = .any, timeout: Double = 12)
      throws -> XCUIElement
    {
      let predicate = NSPredicate(format: "label CONTAINS[c] %@", text)
      let result = app.descendants(matching: kind).matching(predicate).firstMatch
      guard result.waitForExistence(timeout: timeout) else {
        throw FlowFailure.missing(text)
      }
      return result
    }

    enum FlowFailure: Error {
      case missing(String)
      case fixture
    }

    private func button(_ word: String) throws {
      let el = try control(word, kind: .button)
      guard el.isEnabled else { throw FlowFailure.missing("disabled: " + word) }
      el.tap()
    }

    // Flutter exposes selectable text as a read-only field on iOS.
    // Read either accessibility representation without copying it.
    private func pairingPart(_ pattern: String) throws -> String {
      let expression = try NSRegularExpression(pattern: pattern)
      for _ in 0..<5 {
        for el in app.descendants(matching: .any).matching(
          NSPredicate(
            format: "label MATCHES %@ OR value MATCHES %@", ".*" + pattern + ".*",
            ".*" + pattern + ".*")
        ).allElementsBoundByIndex {
          for text in [el.label, el.value as? String ?? ""] {
            if let m = expression.firstMatch(
              in: text, range: NSRange(text.startIndex..., in: text)),
              let range = Range(m.range, in: text)
            {
              return String(text[range])
            }
          }
        }
        sleep(1)
      }
      throw FlowFailure.missing("pairing field")
    }

    private func send(_ request: String, action: String, response: String) throws {
      let editor = app.descendants(matching: .any).matching(
        NSPredicate(
          format: "elementType IN %@",
          [XCUIElement.ElementType.textField.rawValue, XCUIElement.ElementType.textView.rawValue])
      ).firstMatch
      guard editor.waitForExistence(timeout: 10) else { throw FlowFailure.missing("editor") }
      try mark()
      editor.tap()
      // An untouched simulator may present the first-use keyboard sheet.
      // The offline tour must not be a prerequisite for real pairing.
      let welcome = app.keyboards.buttons["Continue"]
      if welcome.waitForExistence(timeout: 2) && welcome.isHittable { welcome.tap() }
      try mark()
      editor.typeText(request)
      try mark()
      sleep(1)
      let submit = app.buttons.matching(NSPredicate(format: "label == %@", action)).firstMatch
      guard submit.waitForExistence(timeout: 3) && submit.isEnabled && submit.isHittable else {
        throw FlowFailure.missing(action)
      }
      try mark()
      submit.tap()
      try mark()
      _ = try control(response, timeout: 60)
      try mark()
    }

    private func mark(_ line: Int = #line) throws {
      let file = FileManager.default.temporaryDirectory.appendingPathComponent("qa-stage")
      try String(line).write(to: file, atomically: true, encoding: .utf8)
    }

    func testSignedIn() throws {
      continueAfterFailure = false
      app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
      try mark()
      app.launch()
      defer { app.terminate() }
      try mark()
      try button("Sign up free")
      try mark()
      try button("Create a free account")
      try mark()
      try button("Show")
      try mark()
      try control("I saved this code").tap()
      try mark()
      try button("Continue")
      try mark()
      try control("Devices", kind: .button).tap()
      try mark()
      try button("Link desktop")
      try mark()
      let account = try pairingPart("#[a-fA-F0-9-]{36}")
      try mark()
      try control("Allow requests").tap()
      try mark()
      try control("Pair in a terminal").tap()
      let command = try pairingPart("aixlarity mobile --allow-goals .+")
      guard command.contains("http://127.0.0.1:61979") else { throw FlowFailure.fixture }
      try mark()
      app.swipeUp()
      try mark()
      let code = try pairingPart("[A-Z2-9]{10}[.][A-Za-z0-9_-]{22}")
      let file = FileManager.default.temporaryDirectory.appendingPathComponent("qa-pair")
      defer { try? FileManager.default.removeItem(at: file) }
      try mark()
      try (account + "\n" + code).write(to: file, atomically: true, encoding: .utf8)
      try mark()
      _ = try control("Aixlarity Mac", timeout: 30)
      try mark()
      try button("Overview")
      try mark()
      try send("Add tests", action: "Send", response: "Integrated, awaiting acceptance")
      _ = try control("of workload limit used")
      // A cold launch must retain the phone key. A planning request must
      // never advance past the plan on the desktop.
      app.terminate()
      try mark()
      app.launch()
      try mark()
      _ = try control("Aixlarity Mac")
      try mark()
      try send("Wait until I say go", action: "Plan", response: "Plan ready")
    }
  #endif
}
