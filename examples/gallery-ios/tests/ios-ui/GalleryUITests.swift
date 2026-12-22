import XCTest

final class GalleryUITests: XCTestCase {
    func testKeyboardFocusEditingAndRotation() throws {
        let app = XCUIApplication()
        app.launch()
        let field = app.descendants(matching: .any)["Text to submit"].firstMatch
        let next = app.buttons[">"].firstMatch
        // The gallery starts on another page. Navigation is the actual compact-phone UI.
        for _ in 0..<80 {
            if field.exists { break }
            XCTAssertTrue(next.waitForExistence(timeout: 10), "Next-page control unavailable")
            next.tap()
        }
        XCTAssertTrue(field.waitForExistence(timeout: 10), "Text page field missing")
        field.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10), "Software keyboard did not appear")
        // Observe the actual gallery echo rather than the test helper's own buffer.
        let echo = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "You typed: ")).firstMatch
        XCTAssertTrue(echo.waitForExistence(timeout: 10), "Gallery text echo missing")
        app.typeText("x")
        let inserted = NSPredicate(format: "label CONTAINS %@", "x")
        expectation(for: inserted, evaluatedWith: echo)
        waitForExpectations(timeout: 10)
        app.typeText(XCUIKeyboardKey.delete.rawValue)
        expectation(for: NSPredicate(format: "label == %@", "You typed: Hello"), evaluatedWith: echo)
        waitForExpectations(timeout: 10)
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        let landscape = NSPredicate { _, _ in
            let frame = app.windows.firstMatch.frame
            return frame.width > frame.height
        }
        expectation(for: landscape, evaluatedWith: app)
        waitForExpectations(timeout: 10)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 10), "Focus/keyboard lost after rotation")
        app.typeText("z")
        expectation(for: NSPredicate(format: "label CONTAINS %@", "z"), evaluatedWith: echo)
        waitForExpectations(timeout: 10)
    }
}
