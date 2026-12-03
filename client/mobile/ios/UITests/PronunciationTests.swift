import XCTest

final class PronunciationTests: XCTestCase {
  @MainActor func testSameNamedBooksAndAudio() throws {
    let env = ProcessInfo.processInfo.environment
    guard let download = env["WIKIT_TEST_DOWNLOAD"], download.hasPrefix("http"),
      let server = env["WIKIT_TEST_SERVER"], server.hasPrefix("http")
    else { throw XCTSkip("Run scripts/wikit.sh test ios with the test dictionary servers.") }

    continueAfterFailure = false
    XCUIDevice.shared.orientation = .portrait
    defer { XCUIDevice.shared.orientation = .portrait }
    let app = XCUIApplication()
    app.launchEnvironment["WIKIT_UI_TEST_LIBRARY"] = UUID().uuidString
    app.launch()
    let isPad = UIDevice.current.userInterfaceIdiom == .pad
    let addButton = app.buttons[isPad ? "sidebar-add-dictionary" : "添加词典"]
    XCTAssertTrue(addButton.waitForExistence(timeout: 30))
    addButton.tap()
    func enterSource(_ address: String, using action: String) {
      let field = app.textFields["词典文件网址或服务器地址"]
      XCTAssertTrue(field.waitForExistence(timeout: 10))
      field.tap()
      field.typeText(address)
      app.buttons[action].tap()
    }
    enterSource(download, using: "download-dictionary")
    XCTAssertTrue(app.buttons["移除"].firstMatch.waitForExistence(timeout: 45))
    app.terminate()
    app.launch()
    let picker = app.buttons["dictionary-picker"]
    XCTAssertTrue(picker.waitForExistence(timeout: 30))
    if isPad {
      app.buttons["sidebar-add-dictionary"].tap()
    } else {
      picker.tap()
      let add = app.buttons["dictionary-picker-add"]
      XCTAssertTrue(add.waitForExistence(timeout: 10))
      add.tap()
    }
    enterSource(server, using: "连接在线词典")
    let registered = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", server)).firstMatch
    if !registered.waitForExistence(timeout: 3) {
      app.swipeUp()
    }
    XCTAssertTrue(registered.waitForExistence(timeout: 30))
    app.terminate()
    app.launch()

    let query = app.textFields["lookup-query"]
    XCTAssertTrue(query.waitForExistence(timeout: 30))
    query.tap()
    query.typeText("hello")
    XCTAssertEqual(query.value as? String, "hello")
    app.buttons["lookup-submit"].tap()
    func checkEntry(_ source: String) {
      let web = app.webViews.firstMatch
      XCTAssertTrue(web.staticTexts["\(source) greeting from Voices."].waitForExistence(timeout: 30))
      for (link, id) in [("MDD pronunciation", "packed"), ("External pronunciation", "loose")] {
        let pronunciation = web.links[link]
        XCTAssertTrue(pronunciation.waitForExistence(timeout: 10))
        let frame = pronunciation.frame
        XCTAssertFalse(frame.isEmpty, "The pronunciation link must have a visible frame.")
        // WebKit's accessibility hit point can be outside the visible link on iPad.
        app.coordinate(withNormalizedOffset: .zero)
          .withOffset(CGVector(dx: frame.midX - app.frame.minX, dy: frame.midY - app.frame.minY))
          .tap()
        XCTAssertTrue(
          web.staticTexts["\(source) \(id) playback ended"].waitForExistence(timeout: 20),
          "\(source) \(link) did not finish playing."
        )
      }
      saveScreenshot("\(source)-pronunciation")
    }
    func saveScreenshot(_ name: String) {
      let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
      attachment.name = name
      attachment.lifetime = .keepAlways
      add(attachment)
    }
    checkEntry("Local")
    if isPad {
      XCUIDevice.shared.orientation = .landscapeLeft
      let frame = app.frame
      XCTAssertGreaterThan(frame.width, frame.height)
      XCTAssertLessThanOrEqual(picker.frame.maxX, frame.maxX)
    }
    picker.tap()
    let online = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Voices · ")).firstMatch
    XCTAssertTrue(online.waitForExistence(timeout: 10))
    XCTAssertTrue(app.buttons["Voices"].exists)
    saveScreenshot("Dictionary-picker")
    if isPad {
      app.buttons["Voices"].tap()
      let heading = app.staticTexts["sidebar-dictionaries"]
      XCTAssertTrue(heading.waitForExistence(timeout: 10))
      let localBook = app.buttons["sidebar-local-dictionary"]
      let onlineBook = app.buttons["sidebar-online-dictionary"]
      XCTAssertTrue(localBook.isHittable)
      XCTAssertTrue(onlineBook.isHittable)
      XCTAssertEqual(localBook.label, "Voices · 本地")
      XCTAssertEqual(onlineBook.label, "Voices · 在线")
      saveScreenshot("iPad-fixed-dictionaries")
      onlineBook.tap()
    } else {
      online.tap()
    }
    XCTAssertEqual(query.value as? String, "hello")
    checkEntry("Online")
    if isPad {
      XCUIDevice.shared.orientation = .portrait
      for page in ["收藏", "历史", "笔记", "词库", "设置"] {
        app.buttons[page].firstMatch.tap()
        XCTAssertTrue(app.staticTexts["sidebar-dictionaries"].isHittable)
        saveScreenshot("iPad-\(page)")
      }
    }
  }
}
