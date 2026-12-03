import WebKit
import XCTest

@testable import Wikit

final class LookupTests: XCTestCase {
  @MainActor func testSwitchDictionaryKeepsWord() async throws {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: root) }
    let service = DictionaryService(root: root)
    let books = try ["First", "Second"].map { name -> String in
      let file = try XCTUnwrap(
        Bundle(for: Self.self).url(forResource: name, withExtension: "wikit"))
      let catalog = try service.request("import", ["source": file.path], as: Catalog.self)
      return try XCTUnwrap(catalog.dictionaries.first { $0.name == name }?.id)
    }
    let reader = Reader(root: root)
    try await reader.refresh()
    reader.query = "cat"
    try await reader.lookup(books[0], reader.query)
    XCTAssertEqual(reader.entry?.count, 0)
    reader.choose(books[1])
    let deadline = Date().addingTimeInterval(10)
    while reader.busy && Date() < deadline { try await Task.sleep(nanoseconds: 10_000_000) }
    XCTAssertFalse(reader.busy)
    XCTAssertEqual(reader.query, "cat")
    XCTAssertTrue(reader.entry?.html.contains("cat is an animal") == true)
    let coordinator = EntryView.Coordinator()
    let document = try XCTUnwrap(reader.entry)
    let web = coordinator.viewer.webView
    web.loadHTMLString(document.html, baseURL: URL(string: document.baseUrl))
    let rendered = expectation(description: "Zebkit viewer renders the word")
    // The hosted simulator can take over 20 seconds to start WebKit processes.
    let renderCheck = Task { @MainActor in
      let deadline = ProcessInfo.processInfo.systemUptime + 50
      while !Task.isCancelled && ProcessInfo.processInfo.systemUptime < deadline {
        if let body = try? await web.evaluateJavaScript("document.body.innerText") as? String,
          body.contains("cat is an animal")
        {
          rendered.fulfill()
          return
        }
        try await Task.sleep(nanoseconds: 100_000_000)
      }
    }
    defer { renderCheck.cancel() }
    await fulfillment(of: [rendered], timeout: 60)
    withExtendedLifetime(coordinator) {}
    XCTAssertEqual(try service.request("snapshot", as: Catalog.self).selected, books[1])
  }
}
