import XCTest

final class RunnerTests: XCTestCase {
    func testMobileIdentity() {
        XCTAssertEqual(Bundle.main.bundleIdentifier, "ai.aixlarity.mobile")
        XCTAssertEqual(Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String, "Aixlarity")
    }
}
