import SwiftUI
import UniformTypeIdentifiers
import WebKit
import ZebkitViewer

@main
@MainActor
struct WikitApp: App {
  @StateObject private var reader = Reader()
  init() { ZebkitViewer.initICU() }
  var body: some Scene {
    WindowGroup {
      ReaderView(reader: reader)
        .preferredColorScheme(
          reader.catalog.appearance == "dark"
            ? .dark : reader.catalog.appearance == "light" ? .light : nil)
    }
  }
}

@MainActor
struct EntryView: UIViewRepresentable {
  let document: Document
  @MainActor final class Coordinator {
    let viewer = ZebkitViewer()
    var current: Document?
  }
  func makeCoordinator() -> Coordinator { Coordinator() }
  func makeUIView(context: Context) -> WKWebView { context.coordinator.viewer.webView }
  func updateUIView(_ view: WKWebView, context: Context) {
    guard context.coordinator.current != document else { return }
    context.coordinator.current = document
    view.loadHTMLString(document.html, baseURL: URL(string: document.baseUrl))
  }
}

@MainActor
struct ReaderView: View {
  @ObservedObject var reader: Reader
  @State private var source = ""
  @State private var previewPath = ""
  @State private var livePreview = false
  @State private var pickingFile = false
  @State private var removeIndex: Int?
  @State private var clearHistory = false
  @State private var started = false
  @FocusState private var editingQuery: Bool

  @Environment(\.horizontalSizeClass) private var sizeClass
  @State private var libraryPage = Page.library
  private var tab: Binding<Page> {
    Binding(
      get: { [.notes, .preview].contains(reader.page) ? .library : reader.page },
      set: { reader.page = $0 == .library ? libraryPage : $0 })
  }
  var body: some View {
    Group {
      if sizeClass == .regular {
        NavigationView {
          List(Page.allCases, id: \.self) { page in
            Button(page.rawValue) { reader.page = page }
          }
          .listStyle(.sidebar)
          .navigationTitle("Wikit")
          content(reader.page)
        }
        .navigationViewStyle(.columns)
      } else {
        TabView(selection: tab) {
          ForEach([Page.search, .favorites, .history, .library], id: \.self) { destination in
            NavigationView { content(destination == .library ? libraryPage : destination) }
              .navigationViewStyle(.stack)
              .tabItem {
                Label(
                  destination.rawValue,
                  systemImage: [
                    Page.search: "magnifyingglass", .favorites: "star", .history: "clock",
                    .library: "books.vertical",
                  ][destination]!)
              }.tag(destination)
          }
        }
      }
    }
    .tint(FolioColors.accent)
    .onChange(of: reader.page) { page in
      if [.library, .notes, .preview].contains(page) { libraryPage = page }
    }
    .task {
      if !started {
        started = true
        reader.start()
      }
    }
    .task(id: livePreview && reader.page == .preview ? previewPath : "") {
      guard livePreview, reader.page == .preview, !previewPath.isEmpty else { return }
      while !Task.isCancelled {
        do { try await Task.sleep(nanoseconds: 1_500_000_000) } catch { return }
        reader.run { try await reader.openPreview(previewPath) }
      }
    }
  }

  private func content(_ destination: Page) -> some View {
    VStack(alignment: .leading, spacing: 12) {
      if destination == .search && sizeClass == .compact {
        Text("Wikit").font(.system(size: 25, weight: .medium, design: .serif))
      }
      if reader.busy { ProgressView().accessibilityLabel("Loading") }
      if !reader.message.isEmpty { Text(reader.message).foregroundStyle(.secondary) }
      switch destination {
      case .search: search
      case .library: library
      case .favorites, .history: bookmarks(destination)
      case .notes:
        TextEditor(text: $reader.notes).accessibilityLabel("笔记")
        Button("保存笔记") {
          reader.run { try await reader.mutate("saveNotes", ["notes": reader.notes]) }
        }
      case .preview:
        TextField("HTML file or folder", text: $previewPath).textFieldStyle(.roundedBorder)
        Button("刷新预览") { reader.run { try await reader.openPreview(previewPath) } }
          .disabled(previewPath.isEmpty)
        Toggle("Live preview", isOn: $livePreview)
        if let document = reader.preview { EntryView(document: document) }
      }
      if destination != .search || (reader.entry?.count ?? 0) == 0 { Spacer(minLength: 0) }
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .padding().foregroundColor(FolioColors.ink).background(FolioColors.canvas).disabled(reader.busy)
    .navigationTitle(destination.rawValue)
    .navigationBarHidden(destination == .search && sizeClass == .compact)
    .toolbar {
      if [.notes, .preview].contains(destination) {
        Button("完成") { reader.page = .library }
      }
    }
  }

  @ViewBuilder private var search: some View {
    if reader.catalog.dictionaries.isEmpty {
      if !reader.busy {
        VStack(alignment: .leading, spacing: 12) {
          Text("添加第一部词典").font(.title.bold())
          Text("可以导入设备上的词典，也可以连接提供查词服务的服务器。").foregroundStyle(.secondary)
          Button("添加词典") { reader.page = .library }.buttonStyle(.bordered)
        }.padding(.top, 48)
      }
    } else {
      HStack(spacing: 8) {
        Image(systemName: "magnifyingglass").foregroundColor(FolioColors.dim).accessibilityHidden(true)
        TextField("输入要查的词", text: $reader.query)
          .textFieldStyle(.plain).focused($editingQuery)
          .textInputAutocapitalization(.never).disableAutocorrection(true).submitLabel(.search)
          .accessibilityIdentifier("lookup-query")
          .onSubmit(submit)
        Button {
          reader.query = ""
          reader.entry = nil
          editingQuery = true
        } label: {
          Image(systemName: "xmark").font(.system(size: 14))
            .frame(width: 44, height: 46)
        }
        .accessibilityLabel("清除输入")
        .accessibilityHidden(reader.query.isEmpty)
        .disabled(reader.query.isEmpty)
        .opacity(reader.query.isEmpty ? 0 : 1)
        let empty = reader.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        Button(action: submit) {
          Text("查词").font(.system(size: 14, weight: .semibold))
            .frame(minWidth: 59, minHeight: 46)
            .foregroundColor(empty ? FolioColors.dim : FolioColors.buttonInk)
            .background(empty ? FolioColors.tint : FolioColors.button, in: RoundedRectangle(cornerRadius: 5))
        }.buttonStyle(.plain).accessibilityIdentifier("lookup-submit").disabled(empty)
      }
      .padding(.leading, 13).padding(.trailing, 3)
      .frame(height: 52)
      .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
      .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(
        editingQuery ? FolioColors.accent : FolioColors.edge, lineWidth: editingQuery ? 2 : 1))
      HStack(spacing: 0) {
        Menu {
          ForEach([false, true], id: \.self) { online in
            let books = reader.catalog.dictionaries.filter { ($0.server != nil) == online }
            if !books.isEmpty {
              Section(online ? "在线词典" : "本地词典") {
                ForEach(books) { book in
                  Button {
                    if reader.selected != book.id { reader.choose(book.id) }
                  } label: {
                    let title = book.server.map { "\(book.name) · \($0)" } ?? book.name
                    if reader.selected == book.id {
                      Label(title, systemImage: "checkmark")
                    } else {
                      Text(title)
                    }
                  }
                }
              }
            }
          }
          Button {
            reader.page = .library
          } label: {
            Label("添加词典…", systemImage: "plus")
          }
        } label: {
          HStack(spacing: 7) {
            Image(systemName: "book")
            VStack(alignment: .leading, spacing: 1) {
              let book = reader.catalog.dictionaries.first { $0.id == reader.selected }
              Text(
                book.map {
                  $0.server == nil ? "选择词典 · 本地" : "选择词典 · 在线"
                } ?? "选择词典"
              )
              .font(.caption).foregroundStyle(.secondary)
              Text(book?.name ?? "选择…")
                .lineLimit(1).truncationMode(.tail)
            }
            Image(systemName: "chevron.down").font(.caption2)
          }
          .font(.subheadline).frame(minHeight: 44)
        }
        .accessibilityIdentifier("dictionary-picker")
        Spacer(minLength: 4)
        if reader.entry != nil && (reader.position > 0 || reader.canAdvance) {
          readingButton("Previous word", "chevron.left") { reader.browse(reader.position - 1) }
            .disabled(reader.position < 1)
          readingButton("Next word", "chevron.right") { reader.browse(reader.position + 1) }
            .disabled(!reader.canAdvance)
        }
        if let entry = reader.entry, let word = entry.word, let book = entry.dictionary,
          (entry.count ?? 0) > 0
        {
          let saved = reader.catalog.favorites.contains(Bookmark(word: word, dictionary: book))
          readingButton(saved ? "Unfavorite" : "Favorite", saved ? "star.fill" : "star") {
            reader.run { try await reader.mutate("favorite", ["dictionary": book, "word": word]) }
          }
        }
      }
      .tint(.primary)
      Divider()
      if let entry = reader.entry {
        if entry.count == 0 {
          Text("没有找到词条").foregroundStyle(.secondary)
        } else {
          EntryView(document: entry).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
      }
    }
  }

  private func readingButton(_ title: String, _ symbol: String, action: @escaping () -> Void)
    -> some View
  {
    Button(action: action) { Image(systemName: symbol).frame(width: 44, height: 44) }
      .accessibilityLabel(Text(title))
  }

  private func submit() {
    let word = reader.query.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !word.isEmpty else { return }
    editingQuery = false
    reader.run { try await reader.lookup(reader.selected, word) }
  }

  @ViewBuilder private var library: some View {
    List {
      Section("Add dictionary") {
        Button("导入本地文件") { pickingFile = true }
        Text("Select the dictionary with its companion files, including MDD archives or pronunciation audio.").font(.footnote).foregroundStyle(.secondary)
        TextField("词典文件网址或服务器地址", text: $source).textInputAutocapitalization(
          .never
        ).autocorrectionDisabled()
        Button("Download dictionary file") {
          reader.run { try await reader.mutate("import", ["source": source]) }
        }.disabled(source.isEmpty)
        Button("连接在线词典") {
          reader.run { try await reader.mutate("addSource", ["source": source]) }
        }.disabled(source.isEmpty)
      }
      Section {
        Button("笔记") { reader.page = .notes }
        Button("预览") { reader.page = .preview }
      }
      Section("词典来源") {
        ForEach(Array(reader.catalog.sources.enumerated()), id: \.offset) { index, source in
          HStack {
            if let url = URL(string: source), url.isFileURL {
              Label(url.lastPathComponent, systemImage: "doc")
            } else {
              Label(source, systemImage: "globe")
            }
            Spacer()
            Button("移除", role: .destructive) { removeIndex = index }
          }
        }
      }
      Picker(
        "外观",
        selection: Binding(
          get: { reader.catalog.appearance },
          set: { value in
            reader.run { try await reader.mutate("appearance", ["appearance": value]) }
          })
      ) { ForEach(["system", "light", "dark"], id: \.self) { Text($0.capitalized).tag($0) } }
    }
    .confirmationDialog(
      "Remove this source?",
      isPresented: Binding(get: { removeIndex != nil }, set: { if !$0 { removeIndex = nil } }),
      presenting: removeIndex
    ) { index in
      Button("移除", role: .destructive) {
        reader.run { try await reader.mutate("removeSource", ["index": index]) }
      }
    }
    .fileImporter(isPresented: $pickingFile, allowedContentTypes: [.data], allowsMultipleSelection: true) { result in
      reader.run {
        let files = try result.get()
        let scoped = files.filter { $0.startAccessingSecurityScopedResource() }
        defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }
        try await reader.mutate("importFiles", ["paths": files.map { $0.path }])
      }
    }
  }

  @ViewBuilder private func bookmarks(_ destination: Page) -> some View {
    let items = destination == .history ? reader.catalog.history : reader.catalog.favorites
    if items.isEmpty { Text("暂无记录").foregroundStyle(.secondary) }
    List(items, id: \.self) { item in
      Button(item.word) { reader.run { try await reader.lookup(item.dictionary, item.word) } }
    }
    if destination == .history && !items.isEmpty {
      Button("清空历史", role: .destructive) { clearHistory = true }
        .confirmationDialog("Clear history?", isPresented: $clearHistory) {
          Button("Clear", role: .destructive) {
            reader.run { try await reader.mutate("clearHistory") }
          }
        }
    }
  }
}
