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
    let device = isPad ? "iPad" : "iPhone"
    let addButton = app.buttons[isPad ? "sidebar-add-dictionary" : "添加词典"]
    XCTAssertTrue(addButton.waitForExistence(timeout: 30))
    saveScreenshot("\(device)-welcome")
    addButton.tap()
    XCTAssertTrue(app.textFields["词典文件网址或服务器地址"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-add-source")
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
    let addNote = app.buttons["open-word-note"]
    XCTAssertTrue(addNote.waitForExistence(timeout: 10))
    addNote.tap()
    let title = app.textFields["word-note-title"]
    XCTAssertTrue(title.waitForExistence(timeout: 10))
    XCTAssertEqual(title.value as? String, "hello")
    saveScreenshot("\(device)-note-editor")
    let editor = app.textViews["word-note-text"]
    XCTAssertTrue(editor.waitForExistence(timeout: 10))
    editor.tap()
    editor.typeText("Personal entry note")
    XCTAssertTrue((editor.value as? String)?.contains("Personal entry note") == true)
    app.buttons["完成输入"].tap()
    XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
    let saveNote = app.buttons["保存笔记"]
    XCTAssertTrue(saveNote.isHittable)
    saveScreenshot("\(device)-note-editor-filled")
    saveNote.tap()
    XCTAssertTrue(app.staticTexts["Personal entry note"].waitForExistence(timeout: 10))
    XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
    saveScreenshot("\(device)-note-detail")
    app.terminate()
    app.launch()
    if !isPad {
      let more = app.buttons["更多工具"]
      XCTAssertTrue(more.waitForExistence(timeout: 10))
      more.tap()
      saveScreenshot("\(device)-more")
    }
    app.buttons["笔记"].firstMatch.tap()
    let storedNote = app.buttons["word-note-1"]
    XCTAssertTrue(storedNote.waitForExistence(timeout: 10))
    saveScreenshot("\(device)-notes-list")
    storedNote.tap()
    app.buttons["打开词条"].tap()
    XCTAssertTrue(app.webViews.firstMatch.staticTexts["Online greeting from Voices."].waitForExistence(timeout: 30))
    app.buttons["Favorite"].tap()
    XCTAssertTrue(app.buttons["Unfavorite"].waitForExistence(timeout: 10))
    let history = isPad ? app.buttons["历史"].firstMatch : app.tabBars.buttons["历史"]
    history.tap()
    let clearHistory = app.buttons["清空历史"]
    XCTAssertTrue(clearHistory.waitForExistence(timeout: 10))
    clearHistory.tap()
    let keepHistory = app.buttons["保留记录"]
    XCTAssertTrue(keepHistory.waitForExistence(timeout: 10))
    saveScreenshot("\(device)-clear-history")
    keepHistory.tap()
    XCTAssertTrue(clearHistory.isHittable)
    if isPad {
      for page in ["收藏", "历史", "笔记", "词库", "设置"] {
        app.buttons[page].firstMatch.tap()
        XCTAssertTrue(app.staticTexts["sidebar-dictionaries"].isHittable)
        saveScreenshot("iPad-\(page)")
      }
    } else {
      app.tabBars.buttons["收藏"].tap()
      saveScreenshot("iPhone-收藏")
      app.tabBars.buttons["历史"].tap()
      saveScreenshot("iPhone-历史")
      app.tabBars.buttons["查词"].tap()
      app.buttons["更多工具"].tap()
      app.buttons["设置"].tap()
    }
    let preferences = app.buttons["settings-reading"]
    XCTAssertTrue(preferences.waitForExistence(timeout: 10))
    saveScreenshot("\(device)-settings")
    app.buttons["settings-appearance"].tap()
    XCTAssertTrue(app.buttons["预览夜间词条"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-appearance")
    app.buttons["返回设置"].tap()
    app.buttons["settings-about"].tap()
    XCTAssertTrue(app.staticTexts["MIT"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-about")
    app.buttons["返回设置"].tap()
    preferences.tap()
    let reading = app.descendants(matching: .any)["reading-font-size"].firstMatch
    XCTAssertTrue(reading.waitForExistence(timeout: 10))
    reading.tap()
    app.buttons["最大 · 22px"].tap()
    XCTAssertTrue(app.switches["显示双语例句"].exists)
    saveScreenshot("\(device)-reading-preferences")
    app.buttons["保存阅读偏好"].tap()
    XCTAssertTrue(app.staticTexts["设置总览"].waitForExistence(timeout: 10))
  }
}
