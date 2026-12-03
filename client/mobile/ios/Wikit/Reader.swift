import SwiftUI

private struct Acknowledgment: Decodable {}
enum Page: String, CaseIterable {
  case search = "查词"
  case favorites = "收藏"
  case history = "历史"
  case clearHistory = "清空历史确认"
  case notes = "笔记"
  case noteDetail = "词条笔记"
  case noteEditor = "编辑笔记"
  case legacyNotes = "旧版笔记"
  case readingPreferences = "阅读偏好"
  case library = "词库"
  case dictionary = "词典详情"
  case addSource = "添加词典"
  case importFile = "导入本地词典"
  case download = "下载到本机"
  case connect = "连接在线词典"
  case importProgress = "导入与索引进度"
  case importSuccess = "导入完成"
  case importError = "导入失败"
  case preview = "预览"
  case more = "更多工具"
  case settings = "设置"
  case appearance = "外观"
  case about = "关于与版本"
}

@MainActor
final class Reader: ObservableObject {
  @Published var catalog = Catalog()
  @Published var page = Page.search
  @Published var query = ""
  @Published var selected = ""
  @Published var entry: Document?
  @Published var preview: Document?
  @Published private(set) var dictionaryDetails: DictionaryDetails?
  @Published private(set) var importedBook: Book?
  @Published private(set) var importProgress: ImportProgress?
  @Published private(set) var importStatistics: ImportStatistics?
  private var importRetryPage = Page.importFile
  @Published var notes = ""
  @Published var openedNote: UInt32?
  @Published var noteTitle = ""
  @Published var noteText = ""
  @Published var readingDraft = ReadingPreferences()
  private var noteEntry: Bookmark?
  private var noteReturn = Page.notes

  var wordNote: WordNote? {
    catalog.wordNotes.first { $0.id == openedNote }
  }

  var currentEntry: Bookmark? {
    guard let entry, (entry.count ?? 0) > 0, (entry.candidates ?? []).isEmpty,
      let dictionary = entry.dictionary, let word = entry.word
    else { return nil }
    return Bookmark(word: word, dictionary: dictionary)
  }
  @Published var message = ""
  @Published var busy = false
  private let service: DictionaryService
  private var trail: [Document] = []
  @Published private(set) var position = -1
  var canAdvance: Bool { position + 1 < trail.count }

  init(root: URL? = nil) {
    let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[
      0]
    #if DEBUG
      // UI tests relaunch the same isolated library while exercising the system controls.
      if root == nil, let value = ProcessInfo.processInfo.environment["WIKIT_UI_TEST_LIBRARY"],
        let id = UUID(uuidString: value)
      {
        service = DictionaryService(root: FileManager.default.temporaryDirectory.appendingPathComponent(id.uuidString))
        return
      }
    #endif
    service = DictionaryService(root: root ?? support.appendingPathComponent("nsh/com.zhqli.wikit"))
  }

  func run(_ block: @escaping () async throws -> Void) {
    guard !busy else { return }
    busy = true
    message = ""
    Task {
      defer { busy = false }
      do { try await block() } catch { message = error.localizedDescription }
    }
  }

  private func call<T: Decodable>(_ action: String, _ args: [String: Any] = [:], as type: T.Type)
    async throws -> T
  {
    let service = self.service
    return try await Task.detached { try service.request(action, args, as: type) }.value
  }
  func refresh() async throws {
    applyCatalog(try await call("snapshot", as: Catalog.self))
  }

  private func applyCatalog(_ value: Catalog) {
    catalog = value
    selected =
      catalog.dictionaries.contains { $0.id == catalog.selected }
      ? catalog.selected : catalog.dictionaries.first?.id ?? ""
    if let book = entry?.dictionary, !catalog.dictionaries.contains(where: { $0.id == book }) {
      entry = nil
    }
    message = catalog.errors.joined(separator: "\n")
  }

  func importDictionary(_ action: String, _ fields: [String: Any]) async throws {
    importedBook = nil
    importProgress = nil
    importStatistics = nil
    importRetryPage = action == "importFiles" ? .importFile : .download
    page = .importProgress
    let watch = Task {
      while !Task.isCancelled {
        try await Task.sleep(nanoseconds: 100_000_000)
        let status = try await call("importProgress", as: ImportStatus.self)
        if !Task.isCancelled { importProgress = status.progress }
      }
    }
    defer { watch.cancel() }
    do {
      let result = try await call(action, fields, as: Catalog.self)
      applyCatalog(result)
      importedBook = result.dictionaries.first { $0.id == result.importedDictionary }
      importStatistics = result.importStatistics
      if page == .importProgress { page = .importSuccess }
    } catch {
      if page == .importProgress { page = .importError }
      throw error
    }
  }
  func retryImport() {
    message = ""
    page = importRetryPage
  }
  func start() {
    run {
      try await self.refresh()
      self.notes = self.catalog.notes
    }
  }
  func lookup(_ dictionary: String, _ word: String, exact: Bool = false) async throws {
    let next = try await call(
      exact ? "lookupHeadword" : "lookup", ["dictionary": dictionary, "word": word], as: Document.self)
    trail = Array((Array(trail.prefix(position + 1)) + [next]).suffix(50))
    browse(trail.count - 1)
    try await refresh()
  }
  func browse(_ index: Int) {
    guard trail.indices.contains(index) else { return }
    position = index
    entry = trail[index]
    query = entry?.word ?? ""
    selected = entry?.dictionary ?? ""
    page = .search
  }
  func choose(_ id: String) {
    if selected == id {
      page = .search
      return
    }
    run {
      let word = self.entry == nil ? "" : self.query.trimmingCharacters(in: .whitespacesAndNewlines)
      _ = try await self.call("select", ["dictionary": id], as: Acknowledgment.self)
      self.selected = id
      self.entry = nil
      self.page = .search
      if !word.isEmpty { try await self.lookup(id, word) }
    }
  }
  func mutate(_ action: String, _ args: [String: Any] = [:]) async throws {
    _ = try await call(action, args, as: Acknowledgment.self)
    try await refresh()
    if action == "saveNotes" { message = "Notes saved" }
  }

  func showDictionary(_ id: String) {
    run {
      self.dictionaryDetails = try await self.call("dictionaryDetails", ["dictionary": id], as: DictionaryDetails.self)
      self.page = .dictionary
    }
  }

  func removeDictionarySource(_ id: String) {
    run {
      try await self.mutate("removeDictionarySource", ["dictionary": id])
      self.trail.removeAll()
      self.position = -1
      self.dictionaryDetails = nil
      self.page = .library
    }
  }
  func showNote(_ note: WordNote) {
    openedNote = note.id
    page = .noteDetail
  }

  func editNote(_ note: WordNote? = nil, for entry: Bookmark? = nil) {
    let match = note ?? entry.flatMap { entry in
      catalog.wordNotes.first { $0.entry == entry }
    }
    noteReturn = page
    openedNote = match?.id
    noteEntry = match?.entry ?? entry
    noteTitle = match?.title ?? entry?.word ?? ""
    noteText = match?.text ?? ""
    page = .noteEditor
  }

  func cancelNote() {
    page = noteReturn
  }

  func saveWordNote() {
    run {
      var fields: [String: Any] = ["title": self.noteTitle, "text": self.noteText]
      if let id = self.openedNote { fields["id"] = id }
      if let entry = self.noteEntry {
        fields["entry"] = ["dictionary": entry.dictionary, "word": entry.word]
      }
      let note = try await self.call("saveWordNote", fields, as: WordNote.self)
      try await self.refresh()
      self.showNote(note)
    }
  }

  func openReadingPreferences() {
    readingDraft = catalog.reading
    page = .readingPreferences
  }

  func saveReadingPreferences() {
    run {
      let data = try JSONEncoder().encode(self.readingDraft)
      let values = try JSONSerialization.jsonObject(with: data)
      try await self.mutate("saveReadingPreferences", ["preferences": values])
      self.page = .settings
    }
  }

  func openPreview(_ path: String) async throws {
    preview = try await call("preview", ["path": path], as: Document.self)
  }

  func previewWord(_ word: String, diagnostics: Bool) async throws {
    preview = try await call("previewLookup", ["dictionary": selected, "word": word, "diagnostics": diagnostics], as: Document.self)
  }
}
