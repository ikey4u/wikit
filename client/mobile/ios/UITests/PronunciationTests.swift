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
    XCTAssertTrue(app.buttons["source-download"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-add-source")
    app.buttons["source-local"].tap()
    XCTAssertTrue(app.buttons["选择词典文件"].waitForExistence(timeout: 10))
    XCTAssertFalse(app.buttons["开始导入"].isEnabled)
    saveScreenshot("\(device)-import")
    app.buttons["取消"].tap()
    func enterSource(_ address: String, category: String, using action: String) {
      let row = app.buttons["source-\(category)"]
      XCTAssertTrue(row.waitForExistence(timeout: 10))
      row.tap()
      let field = app.textFields["dictionary-source-address"]
      XCTAssertTrue(field.waitForExistence(timeout: 10))
      field.tap()
      field.typeText(address)
      saveScreenshot("\(device)-\(category)")
      app.buttons[action].tap()
    }
    enterSource(download, category: "download", using: "download-dictionary")
    XCTAssertTrue(app.staticTexts["导入与索引进度"].waitForExistence(timeout: 5))
    saveScreenshot("\(device)-import-progress")
    XCTAssertTrue(app.buttons["查看词典"].waitForExistence(timeout: 45))
    XCTAssertTrue(app.staticTexts["词头"].exists)
    XCTAssertTrue(app.staticTexts["总大小"].exists)
    saveScreenshot("\(device)-import-success")
    app.buttons["查看词典"].tap()
    XCTAssertTrue(app.staticTexts["Voices.mdx"].waitForExistence(timeout: 20))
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
    enterSource(server, category: "connect", using: "connect-dictionary")
    let registered = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", server)).firstMatch
    if !registered.waitForExistence(timeout: 3) {
      app.swipeUp()
    }
    XCTAssertTrue(registered.waitForExistence(timeout: 30))
    for origin in ["在线", "本地"] {
      let row = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH %@ AND label == %@",
        "dictionary-details-", "Voices · \(origin)")).firstMatch
      if !row.isHittable { app.swipeDown() }
      XCTAssertTrue(row.waitForExistence(timeout: 10))
      row.tap()
      XCTAssertTrue(app.staticTexts[origin == "在线" ? "在线服务器" : "本机文件"].waitForExistence(timeout: 20))
      if origin == "本地" { XCTAssertTrue(app.staticTexts["Voices.mdx"].exists) }
      let remove = app.buttons[origin == "在线" ? "移除服务器" : "移除词典"]
      remove.tap()
      let cancel = app.alerts.buttons["取消"]
      XCTAssertTrue(cancel.waitForExistence(timeout: 5))
      cancel.tap()
      saveScreenshot("\(device)-dictionary-\(origin == "在线" ? "online" : "local")")
      app.buttons["dictionary-detail-back"].tap()
    }
    app.terminate()
    app.launch()

    let query = app.textFields["lookup-query"]
    XCTAssertTrue(query.waitForExistence(timeout: 30))
    query.tap()
    query.typeText("hell")
    XCTAssertEqual(query.value as? String, "hell")
    app.buttons["lookup-submit"].tap()
    let candidate = app.buttons["lookup-candidate-hello"]
    XCTAssertTrue(candidate.waitForExistence(timeout: 20))
    saveScreenshot("\(device)-results")
    candidate.tap()
    XCTAssertEqual(query.value as? String, "hello")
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
    let pickerAdd = app.buttons["dictionary-picker-add"]
    picker.tap()
    if isPad, !pickerAdd.waitForExistence(timeout: 4) {
      XCTAssertTrue(picker.isHittable)
      picker.tap()
    }
    XCTAssertTrue(pickerAdd.waitForExistence(timeout: 10), "The dictionary picker must open after rotation.")
    let localInPicker = app.buttons["Voices"]
    XCTAssertTrue(localInPicker.waitForExistence(timeout: 10))
    let online = app.buttons.matching(NSPredicate(
      format: "label BEGINSWITH %@ AND NOT (identifier BEGINSWITH %@)", "Voices · ", "sidebar-"
    )).firstMatch
    XCTAssertTrue(online.waitForExistence(timeout: 10))
    saveScreenshot("Dictionary-picker")
    if isPad {
      localInPicker.tap()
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
    let dismissEditor = app.buttons["完成输入"]
    editor.tap()
    if !dismissEditor.waitForExistence(timeout: 3) {
      editor.coordinate(withNormalizedOffset: CGVector(dx: 0.12, dy: 0.20)).tap()
    }
    XCTAssertTrue(dismissEditor.waitForExistence(timeout: 10))
    editor.typeText("Personal entry note")
    let typed = XCTNSPredicateExpectation(
      predicate: NSPredicate(format: "value CONTAINS %@", "Personal entry note"), object: editor)
    XCTAssertEqual(XCTWaiter.wait(for: [typed], timeout: 10), .completed)
    dismissEditor.tap()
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
    let history = isPad ? app.buttons["历史"].firstMatch : app.buttons["phone-tab-history"]
    history.tap()
    let clearHistory = app.buttons["清空历史"]
    XCTAssertTrue(clearHistory.waitForExistence(timeout: 10))
    clearHistory.tap()
    let keepHistory = app.buttons["保留记录"]
    XCTAssertTrue(keepHistory.waitForExistence(timeout: 10))
    XCTAssertTrue(app.staticTexts["当前设备"].exists)
    XCTAssertTrue(app.staticTexts["记录数"].exists)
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
      app.buttons["phone-tab-favorites"].tap()
      saveScreenshot("iPhone-收藏")
      app.buttons["phone-tab-history"].tap()
      saveScreenshot("iPhone-历史")
      app.buttons["phone-tab-search"].tap()
      app.buttons["更多工具"].tap()
      app.buttons["设置"].tap()
    }
    let preferences = app.buttons["settings-reading"]
    XCTAssertTrue(preferences.waitForExistence(timeout: 10))
    saveScreenshot("\(device)-settings")
    app.buttons["settings-connect"].tap()
    XCTAssertTrue(app.textFields["dictionary-source-address"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-settings-connect")
    app.buttons["取消"].tap()
    XCTAssertTrue(preferences.waitForExistence(timeout: 10))
    app.buttons["settings-appearance"].tap()
    XCTAssertTrue(app.buttons["预览夜间词条"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-appearance")
    func returnToSettings() {
      let back = app.buttons["settings-back"]
      XCTAssertTrue(back.waitForExistence(timeout: 10))
      back.tap()
      if !preferences.waitForExistence(timeout: 4), back.isHittable {
        back.tap()
      }
      XCTAssertTrue(preferences.waitForExistence(timeout: 10), "The settings overview must reopen.")
    }
    returnToSettings()
    app.buttons["settings-about"].tap()
    XCTAssertTrue(app.staticTexts["MIT"].waitForExistence(timeout: 10))
    saveScreenshot("\(device)-about")
    returnToSettings()
    preferences.tap()
    let reading = app.descendants(matching: .any)["reading-font-size"].firstMatch
    XCTAssertTrue(reading.waitForExistence(timeout: 10))
    XCTAssertTrue(app.buttons["reading-line-spacing"].exists)
    reading.tap()
    app.buttons["最大 · 22px"].tap()
    XCTAssertTrue(app.switches["显示双语例句"].exists)
    saveScreenshot("\(device)-reading-preferences")
    app.buttons["保存阅读偏好"].tap()
    XCTAssertTrue(app.staticTexts["设置总览"].waitForExistence(timeout: 10))
    if isPad {
      let tools = app.buttons["sidebar-more"]
      XCTAssertTrue(tools.isHittable)
      tools.tap()
      XCTAssertTrue(app.staticTexts["笔记与设置入口"].waitForExistence(timeout: 10))
      XCTAssertTrue(app.staticTexts["sidebar-dictionaries"].isHittable)
      saveScreenshot("iPad-more")
      app.buttons["开发预览"].tap()
    } else {
      app.buttons["phone-tab-search"].tap()
      app.buttons["更多工具"].tap()
      app.buttons["预览"].tap()
    }
    let preview = app.textFields["preview-word"]
    XCTAssertTrue(preview.waitForExistence(timeout: 10))
    XCTAssertEqual(preview.value as? String, "hello")
    app.buttons["preview-refresh"].tap()
    XCTAssertTrue(app.webViews.firstMatch.staticTexts["Online greeting from Voices."].waitForExistence(timeout: 30))
    saveScreenshot("\(device)-dictionary-preview")
    app.buttons["资源诊断"].tap()
    XCTAssertTrue(app.webViews.firstMatch.staticTexts["当前词条未报告资源错误。"].waitForExistence(timeout: 15))
    saveScreenshot("\(device)-preview-diagnostics")
    app.buttons["本地 HTML"].tap()
    XCTAssertTrue(app.textFields["HTML file or folder"].waitForExistence(timeout: 10))
    if isPad {
      app.buttons["设置"].firstMatch.tap()
    } else {
      app.buttons["phone-tab-search"].tap()
      app.buttons["更多工具"].tap()
      app.buttons["设置"].tap()
    }
    app.buttons["settings-appearance"].tap()
    app.buttons["预览夜间词条"].tap()
    XCTAssertTrue(app.webViews.firstMatch.staticTexts["Online greeting from Voices."].waitForExistence(timeout: 30))
    saveScreenshot("\(device)-night")
  }
}
