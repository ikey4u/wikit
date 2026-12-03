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
  @Environment(\.colorScheme) private var colorScheme
  @MainActor final class Coordinator {
    let viewer = ZebkitViewer()
    var current: Document?
    var colorScheme: ColorScheme?
  }
  func makeCoordinator() -> Coordinator { Coordinator() }
  func makeUIView(context: Context) -> WKWebView { context.coordinator.viewer.webView }
  func updateUIView(_ view: WKWebView, context: Context) {
    guard context.coordinator.current != document || context.coordinator.colorScheme != colorScheme else { return }
    context.coordinator.current = document
    context.coordinator.colorScheme = colorScheme
    let media = colorScheme == .dark ? "all" : "not all"
    let html = document.html.replacingOccurrences(
      of: #"id="wikit-night" media="(prefers-color-scheme: dark)""#,
      with: #"id="wikit-night" media="\#(media)""#)
    view.loadHTMLString(html, baseURL: URL(string: document.baseUrl))
  }
}

@MainActor
struct ReaderView: View {
  @ObservedObject var reader: Reader
  @State private var source = ""
  @State private var sourceReturn = Page.addSource
  @State private var previewPath = ""
  @State private var previewWord = ""
  @State private var previewLocalFile = false
  @State private var livePreview = false
  @State private var pickingFile = false
  @State private var importFiles: [URL] = []
  @State private var choosingDictionary = false
  @State private var removeIndex: Int?
  @State private var confirmingDictionaryRemoval = false
  @State private var started = false
  @FocusState private var editingQuery: Bool

  @Environment(\.horizontalSizeClass) private var sizeClass
  @State private var libraryPage = Page.library
  private let libraryDestinations: [Page] = [
    .library, .dictionary, .addSource, .notes, .noteDetail, .noteEditor, .legacyNotes, .preview, .more, .settings,
    .readingPreferences, .appearance, .about, .importFile, .download, .connect, .importProgress, .importSuccess, .importError
  ]

  private var phoneSelection: Page {
    if reader.page == .clearHistory { return .history }
    return libraryDestinations.contains(reader.page) ? .library : reader.page
  }

  var body: some View {
    Group {
      if sizeClass == .regular {
        GeometryReader { geometry in
          let sidebarWidth: CGFloat = geometry.size.width > 980 ? 165 : 155
          HStack(spacing: 0) {
            FolioSidebar(
              page: reader.page,
              books: reader.catalog.dictionaries,
              selected: reader.selected,
              busy: reader.busy,
              navigate: { reader.page = $0 },
              choose: { book in
                editingQuery = false
                if reader.selected == book.id {
                  reader.page = .search
                } else {
                  reader.choose(book.id)
                }
              }
            )
            .frame(width: sidebarWidth)
            content(reader.page)
              .frame(width: max(0, geometry.size.width - sidebarWidth), height: geometry.size.height)
              .clipped()
          }
        }
      } else {
        NavigationView { content(reader.page) }
          .navigationViewStyle(.stack)
          .safeAreaInset(edge: .bottom, spacing: 0) { phoneNavigation }
      }
    }
    .tint(FolioColors.accent)
    .sheet(isPresented: Binding(
      get: { sizeClass != .regular && choosingDictionary },
      set: { choosingDictionary = $0 }
    )) { pickerSheet }
    .onChange(of: reader.page) { page in
      if libraryDestinations.contains(page) { libraryPage = page }
    }
    .task {
      if !started {
        started = true
        reader.start()
      }
    }
    .task(id: previewLocalFile && livePreview && reader.page == .preview ? previewPath : "") {
      guard previewLocalFile, livePreview, reader.page == .preview, !previewPath.isEmpty else { return }
      while !Task.isCancelled {
        do { try await Task.sleep(nanoseconds: 1_500_000_000) } catch { return }
        reader.run { try await reader.openPreview(previewPath) }
      }
    }
  }

  private var phoneNavigation: some View {
    HStack(spacing: 0) {
      phoneTab(.search, icon: "magnifyingglass", identifier: "search")
      phoneTab(.favorites, icon: "bookmark", identifier: "favorites")
      phoneTab(.history, icon: "clock.arrow.circlepath", identifier: "history")
      phoneTab(.library, icon: "books.vertical", identifier: "library")
    }
    .padding(.horizontal, 10)
    .background(FolioColors.paper.ignoresSafeArea(edges: .bottom))
    .overlay(alignment: .top) { Rectangle().fill(FolioColors.line).frame(height: 1) }
  }

  private func phoneTab(_ page: Page, icon: String, identifier: String) -> some View {
    let selected = phoneSelection == page
    return Button {
      editingQuery = false
      reader.page = page == .library ? libraryPage : page
    } label: {
      VStack(spacing: 4) {
        Image(systemName: icon).font(.system(size: 18))
        Text(page.rawValue).font(.caption2)
      }
      .frame(maxWidth: .infinity, minHeight: 48)
      .contentShape(Rectangle())
      .foregroundStyle(selected ? FolioColors.accent : FolioColors.dim)
    }
    .buttonStyle(.plain)
    .accessibilityLabel(page.rawValue)
    .accessibilityIdentifier("phone-tab-\(identifier)")
    .accessibilityAddTraits(selected ? .isSelected : [])
  }

  private func content(_ destination: Page) -> some View {
    VStack(alignment: .leading, spacing: 12) {
      if sizeClass == .regular && !reader.catalog.dictionaries.isEmpty {
        HStack(spacing: 18) {
          lookupField
          dictionaryMenu.fixedSize(horizontal: true, vertical: false)
          Spacer(minLength: 0)
        }
        .frame(minHeight: 52)
        Divider()
      }
      if destination == .search && sizeClass == .compact {
        HStack {
          Text("Wikit").font(.system(size: 29, weight: .bold, design: .serif).italic())
          Spacer()
          Menu {
            Button("笔记") { reader.page = .notes }
            Button("预览") { reader.page = .preview }
            Button("设置") { reader.page = .settings }
          } label: {
            Image(systemName: "ellipsis").frame(width: 44, height: 44)
          }.accessibilityLabel("更多工具")
        }
        .frame(minHeight: 53)
      }
      if reader.busy && destination != .importProgress { ProgressView().accessibilityLabel("Loading") }
      if !reader.message.isEmpty && destination != .importError { Text(reader.message).foregroundStyle(.secondary) }
      switch destination {
      case .search: search
      case .library: library
      case .dictionary: dictionaryDetails
      case .addSource: sourceOptions
      case .importFile, .download, .connect: sourceForm(destination)
      case .importProgress, .importSuccess, .importError: importFlow(destination)
      case .favorites, .history: bookmarks(destination)
      case .clearHistory: clearHistoryPage
      case .notes, .noteDetail, .noteEditor, .legacyNotes, .readingPreferences:
        FolioReadingPages(reader: reader)
      case .settings:
        pageHeading("设置总览")
        settings
      case .appearance: appearance
      case .about: about
      case .more: moreTools
      case .preview:
        previewPage
      }
      if destination != .search || (reader.entry?.count ?? 0) == 0 { Spacer(minLength: 0) }
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .padding(.horizontal, sizeClass == .regular ? 40 : 20)
    .padding(.vertical, sizeClass == .regular ? 13 : 4)
    .foregroundColor(FolioColors.ink).background(FolioColors.canvas).disabled(reader.busy)
    .navigationTitle(destination.rawValue)
    .navigationBarHidden(sizeClass == .compact && [
      .search, .dictionary, .appearance, .about, .noteDetail, .noteEditor, .legacyNotes, .readingPreferences,
      .importFile, .download, .connect, .importProgress, .importSuccess, .importError,
    ].contains(destination))
    .toolbar {
      if [.addSource, .notes, .preview, .settings].contains(destination) {
        Button("完成") { reader.page = .library }
      }
    }
  }

  private var previewPage: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack {
        pageHeading(previewLocalFile ? "本地 HTML 预览" : "词典实时预览")
        if !previewLocalFile {
          Button("资源诊断") { reader.run { try await reader.previewWord(previewWord, diagnostics: true) } }
            .disabled(reader.selected.isEmpty || previewWord.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
        Button(previewLocalFile ? "预览词条" : "本地 HTML") {
          previewLocalFile.toggle()
          livePreview = false
          reader.preview = nil
          reader.message = ""
        }
      }
      if previewLocalFile {
        TextField("HTML file or folder", text: $previewPath).textFieldStyle(.roundedBorder)
        Button("刷新预览") { reader.run { try await reader.openPreview(previewPath) } }
          .disabled(previewPath.isEmpty)
        Toggle("实时预览", isOn: $livePreview)
      } else {
        Text(reader.catalog.dictionaries.first(where: { $0.id == reader.selected })?.name ?? "先在词库添加一部词典")
          .font(.caption).foregroundStyle(FolioColors.dim)
        HStack {
          TextField("词条", text: $previewWord).textFieldStyle(.roundedBorder)
            .accessibilityIdentifier("preview-word")
            .onSubmit { if !reader.selected.isEmpty { reader.run { try await reader.previewWord(previewWord, diagnostics: false) } } }
          Button("刷新") { reader.run { try await reader.previewWord(previewWord, diagnostics: false) } }
            .buttonStyle(FolioPrimaryButtonStyle())
            .accessibilityIdentifier("preview-refresh")
            .disabled(reader.selected.isEmpty || previewWord.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
      }
      if let document = reader.preview { EntryView(document: document) }
    }
    .onAppear { if previewWord.isEmpty { previewWord = reader.query } }
  }

  @ViewBuilder private var search: some View {
    if reader.catalog.dictionaries.isEmpty {
      if !reader.busy {
        VStack(alignment: .leading, spacing: 12) {
          Text("添加第一部词典").font(.title.bold())
          Text("可以导入设备上的词典，也可以连接提供查词服务的服务器。").foregroundStyle(.secondary)
          Button("添加词典") { reader.page = .addSource }.buttonStyle(.bordered)
        }.padding(.top, 48)
      }
    } else {
      if sizeClass != .regular { lookupField }
      HStack(spacing: 0) {
        if sizeClass != .regular { dictionaryMenu }
        Spacer(minLength: 4)
        if reader.entry != nil && (reader.position > 0 || reader.canAdvance) {
          readingButton("Previous word", "chevron.left") { reader.browse(reader.position - 1) }
            .disabled(reader.position < 1)
          readingButton("Next word", "chevron.right") { reader.browse(reader.position + 1) }
            .disabled(!reader.canAdvance)
        }
        if let entry = reader.entry, let word = entry.word, let book = entry.dictionary,
          (entry.count ?? 0) > 0, (entry.candidates ?? []).isEmpty
        {
          readingButton("写笔记", "square.and.pencil") {
            reader.editNote(for: reader.currentEntry)
          }.accessibilityIdentifier("open-word-note")
          let saved = reader.catalog.favorites.contains(Bookmark(word: word, dictionary: book))
          readingButton(saved ? "Unfavorite" : "Favorite", saved ? "star.fill" : "star") {
            reader.run { try await reader.mutate("favorite", ["dictionary": book, "word": word]) }
          }
        }
      }
      .tint(.primary)
      Divider()
      if let entry = reader.entry {
        if let candidates = entry.candidates, !candidates.isEmpty, let dictionary = entry.dictionary {
          VStack(alignment: .leading, spacing: 10) {
            pageHeading("查询结果")
            Text("当前词典").font(.caption).foregroundStyle(FolioColors.dim)
            ScrollView {
              LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(candidates) { candidate in
                  Button {
                    reader.run { try await reader.lookup(dictionary, candidate.word, exact: true) }
                  } label: {
                    HStack {
                      VStack(alignment: .leading, spacing: 5) {
                        Text(candidate.word).fontWeight(.semibold)
                        if !candidate.excerpt.isEmpty {
                          Text(candidate.excerpt).font(.subheadline).foregroundStyle(FolioColors.dim).lineLimit(2)
                        }
                      }
                      Spacer()
                      Image(systemName: "chevron.right").font(.caption2).foregroundStyle(FolioColors.dim)
                    }.padding(.vertical, 12).contentShape(Rectangle())
                  }.buttonStyle(.plain)
                    .accessibilityIdentifier("lookup-candidate-\(candidate.word)")
                  Divider()
                }
              }
            }
          }
        } else if entry.count == 0 {
          Text("没有找到词条").foregroundStyle(.secondary)
        } else {
          EntryView(document: entry).frame(maxWidth: .infinity, maxHeight: .infinity)
        }
      } else if !reader.catalog.history.isEmpty && reader.query.isEmpty {
        recentLookups
      }
    }
  }

  private var recentLookups: some View {
    VStack(alignment: .leading, spacing: 12) {
      if sizeClass == .regular { pageHeading("查词") }
      if let recent = reader.catalog.history.first {
        Text("继续阅读").font(.caption.weight(.semibold)).foregroundStyle(FolioColors.dim)
        Button {
          reader.run { try await reader.lookup(recent.dictionary, recent.word) }
        } label: {
          HStack {
            Text(recent.word).font(.system(size: 29, weight: .medium, design: .serif))
            Spacer()
            Image(systemName: "arrow.right")
          }
          .padding(16)
          .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
          .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
        }
        .buttonStyle(.plain)
      }
      Text("最近查过").font(.caption.weight(.semibold)).foregroundStyle(FolioColors.dim)
      ForEach(Array(reader.catalog.history.prefix(4)), id: \.self) { item in
        Button {
          reader.run { try await reader.lookup(item.dictionary, item.word) }
        } label: {
          HStack {
            Text(item.word)
            Spacer()
            Image(systemName: "chevron.right").foregroundStyle(FolioColors.dim)
          }.frame(minHeight: 36).contentShape(Rectangle())
        }.buttonStyle(.plain)
        Divider()
      }
    }
    .padding(.top, sizeClass == .regular ? 28 : 12)
  }

  private var lookupField: some View {
    HStack(spacing: 8) {
      Image(systemName: "magnifyingglass").foregroundColor(FolioColors.dim).accessibilityHidden(true)
      TextField("输入单词或词组", text: $reader.query)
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
          .frame(width: sizeClass == .regular ? 34 : 44, height: 40)
      }
      .accessibilityLabel("清除输入")
      .accessibilityHidden(reader.query.isEmpty)
      .disabled(reader.query.isEmpty)
      .opacity(reader.query.isEmpty ? 0 : 1)
      let empty = reader.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
      Button(action: submit) {
        Text("查词").font(.system(size: 14, weight: .semibold))
          .frame(minWidth: sizeClass == .regular ? 54 : 59, minHeight: sizeClass == .regular ? 38 : 46)
          .foregroundColor(empty ? FolioColors.dim : FolioColors.buttonInk)
          .background(empty ? FolioColors.tint : FolioColors.button, in: RoundedRectangle(cornerRadius: 5))
      }.buttonStyle(.plain).accessibilityIdentifier("lookup-submit").disabled(empty)
    }
    .padding(.leading, 13).padding(.trailing, 3)
    .frame(height: sizeClass == .regular ? 46 : 52)
    .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(
      editingQuery ? FolioColors.accent : FolioColors.edge, lineWidth: editingQuery ? 2 : 1))
    .frame(maxWidth: sizeClass == .regular ? 544 : .infinity)
  }

  @ViewBuilder private var dictionaryMenu: some View {
    if sizeClass == .regular {
      dictionaryPickerButton
        .popover(isPresented: $choosingDictionary, arrowEdge: .top) {
          pickerSheet.frame(width: 320, height: pickerHeight)
        }
    } else {
      dictionaryPickerButton
    }
  }

  private var pickerHeight: CGFloat {
    let categories = Set(reader.catalog.dictionaries.map { $0.server != nil }).count
    return min(460, 122 + CGFloat(reader.catalog.dictionaries.count) * 55 + CGFloat(categories) * 34)
  }

  private var dictionaryPickerButton: some View {
    Button {
      editingQuery = false
      choosingDictionary = true
    } label: {
      HStack(spacing: 7) {
        Image(systemName: "book")
        VStack(alignment: .leading, spacing: 1) {
          let book = reader.catalog.dictionaries.first { $0.id == reader.selected }
          Text("选择词典")
            .font(.caption).foregroundStyle(.secondary)
          Text(book?.name ?? "选择…")
            .lineLimit(1).truncationMode(.tail)
            .frame(maxWidth: 150, alignment: .leading)
        }
        if let book = reader.catalog.dictionaries.first(where: { $0.id == reader.selected }) {
          Rectangle().fill(FolioColors.line).frame(width: 1, height: 20)
          Text(book.server == nil ? "本地" : "在线")
            .font(.caption)
            .foregroundStyle(FolioColors.accent)
        }
        Image(systemName: "chevron.down").font(.caption2)
      }
      .font(.subheadline).frame(minHeight: 44)
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityIdentifier("dictionary-picker")
  }

  @ViewBuilder private var pickerSheet: some View {
    let picker = FolioDictionaryPicker(
      books: reader.catalog.dictionaries,
      selected: reader.selected,
      close: { choosingDictionary = false },
      choose: { book in
        choosingDictionary = false
        reader.choose(book.id)
      },
      add: {
        choosingDictionary = false
        reader.page = .addSource
      }
    )
    if #available(iOS 16.0, *), sizeClass == .compact {
      picker.presentationDetents([.medium, .large]).presentationDragIndicator(.visible)
    } else {
      picker
    }
  }

  private func readingButton(_ title: String, _ symbol: String, action: @escaping () -> Void)
    -> some View
  {
    Button(action: action) {
      Image(systemName: symbol).frame(width: 44, height: 44).contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityLabel(Text(title))
  }

  private func submit() {
    let word = reader.query.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !word.isEmpty else { return }
    editingQuery = false
    reader.run { try await reader.lookup(reader.selected, word) }
  }

  private func pageHeading(_ title: String) -> some View {
    Text(title)
      .font(.system(size: 28, weight: .semibold, design: .serif))
      .frame(maxWidth: .infinity, alignment: .leading)
      .padding(.top, 12)
      .accessibilityAddTraits(.isHeader)
  }

  private var library: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack {
        pageHeading("词库")
        Button { reader.page = .addSource } label: { Label("添加词典", systemImage: "plus") }
          .buttonStyle(.bordered)
      }
      List {
        ForEach([false, true], id: \.self) { online in
          let books = reader.catalog.dictionaries.filter { ($0.server != nil) == online }
          if !books.isEmpty {
            Section(online ? "在线词典" : "本地词典") {
              ForEach(books) { book in
                Button { reader.showDictionary(book.id) } label: {
                  Label {
                    VStack(alignment: .leading, spacing: 3) {
                      Text(book.name)
                      Text(book.server ?? "本机文件").font(.caption).foregroundStyle(FolioColors.dim)
                    }
                  } icon: {
                    Image(systemName: online ? "globe" : "internaldrive")
                  }
                }
                .accessibilityLabel("\(book.name) · \(online ? "在线" : "本地")")
                .accessibilityIdentifier("dictionary-details-\(book.id)")
                .listRowBackground(FolioColors.paper)
              }
            }
          }
        }
        if !reader.catalog.sources.isEmpty {
          Section("词典来源") {
            ForEach(Array(reader.catalog.sources.enumerated()), id: \.offset) { index, location in
              HStack {
                if let url = URL(string: location), url.isFileURL {
                  Label(url.lastPathComponent, systemImage: "doc")
                } else {
                  Label(location, systemImage: "globe")
                }
                Spacer()
                Button("移除", role: .destructive) { removeIndex = index }
                  .buttonStyle(.borderless)
              }
              .listRowBackground(FolioColors.paper)
            }
          }
        }
        Section {
          Button("笔记") { reader.page = .notes }.listRowBackground(FolioColors.paper)
          Button("预览") { reader.page = .preview }.listRowBackground(FolioColors.paper)
          Button("设置") { reader.page = .settings }.listRowBackground(FolioColors.paper)
        }
      }
      .listStyle(.plain)
    }
    .confirmationDialog(
      "移除这个词典来源？",
      isPresented: Binding(get: { removeIndex != nil }, set: { if !$0 { removeIndex = nil } }),
      presenting: removeIndex
    ) { index in
      Button("移除", role: .destructive) {
        reader.run { try await reader.mutate("removeSource", ["index": index]) }
      }
    }
  }

  @ViewBuilder private var dictionaryDetails: some View {
    if let details = reader.dictionaryDetails {
      ScrollView {
        VStack(alignment: .leading, spacing: 14) {
          HStack {
            pageHeading(details.name)
            Button("查词") { reader.choose(details.id) }
              .buttonStyle(FolioPrimaryButtonStyle())
              .accessibilityIdentifier("dictionary-detail-lookup")
          }
          metadataRow("来源", details.server == nil ? "本机文件" : "在线服务器")
          if let server = details.server { metadataRow("服务器", server) }
          if let filename = details.filename { metadataRow("词典文件", filename) }
          if let format = details.format { metadataRow("格式", format) }
          metadataRow("语言", details.language ?? "未标注")
          if !details.companions.isEmpty { metadataRow("配套文件", details.companions.joined(separator: "、")) }
          HStack {
            Button("返回词库") { reader.page = .library }
              .accessibilityIdentifier("dictionary-detail-back")
            Spacer()
            Button(details.server == nil ? "移除词典" : "移除服务器", role: .destructive) {
              confirmingDictionaryRemoval = true
            }
          }.buttonStyle(.bordered)
        }
      }
      .alert(details.server == nil ? "移除这部词典？" : "移除这个服务器？", isPresented: $confirmingDictionaryRemoval) {
        Button("取消", role: .cancel) {}
        Button("确认移除", role: .destructive) { reader.removeDictionarySource(details.id) }
      } message: {
        Text(details.server == nil ? "词典会从词库中移除。" : "此服务器上的 \(details.sourceCount) 部词典将从词库中移除。")
      }
    }
  }

  private func metadataRow(_ label: String, _ value: String) -> some View {
    VStack(spacing: 10) {
      Divider()
      HStack(alignment: .firstTextBaseline) {
        Text(label).fontWeight(.medium)
        Spacer()
        Text(value).foregroundStyle(FolioColors.dim).multilineTextAlignment(.trailing)
      }
    }
  }

  private var sourceOptions: some View {
    VStack(spacing: 10) {
      if sizeClass == .regular { pageHeading("添加词典") }
      settingsRow("导入本地文件", "选择词典主文件、MDD 和外挂音频") {
        sourceReturn = .addSource
        reader.page = .importFile
      }.accessibilityIdentifier("source-local")
      settingsRow("从网址下载", "保存到设备，可离线使用") {
        source = ""
        sourceReturn = .addSource
        reader.page = .download
      }.accessibilityIdentifier("source-download")
      settingsRow("连接在线词典", "使用 Wikit 服务器查词") {
        openServerConnection(returningTo: .addSource)
      }.accessibilityIdentifier("source-connect")
      Button("返回词库") { reader.page = .library }
    }
  }

  private func sourceForm(_ page: Page) -> some View {
    let local = page == .importFile
    let online = page == .connect
    return VStack(alignment: .leading, spacing: 16) {
      pageHeading(page.rawValue)
      if local {
        Button { pickingFile = true } label: {
          Label("选择词典文件", systemImage: "folder")
        }.buttonStyle(.bordered)
        Text("Wikit、MDX、StarDict、DICT、XDXF，可同时选择配套文件。")
          .font(.footnote).foregroundStyle(FolioColors.dim)
        ForEach(importFiles, id: \.self) { file in
          Label(file.lastPathComponent, systemImage: "doc")
        }
        Button("开始导入") { startFileImport() }
          .buttonStyle(FolioPrimaryButtonStyle())
          .disabled(importFiles.isEmpty || reader.busy)
      } else {
        TextField(online ? "Wikit 服务地址" : "词典文件地址", text: $source)
          .textInputAutocapitalization(.never).autocorrectionDisabled()
          .textFieldStyle(.roundedBorder)
          .accessibilityIdentifier("dictionary-source-address")
        Text(online ? "查词时从服务器读取释义与发音。" : "配套文件应与词典放在同一服务器目录。")
          .font(.footnote).foregroundStyle(FolioColors.dim)
        Button(online ? "连接服务器" : "开始下载") {
          addSource(online ? "addSource" : "import")
        }
        .accessibilityIdentifier(online ? "connect-dictionary" : "download-dictionary")
        .buttonStyle(FolioPrimaryButtonStyle())
        .disabled(reader.busy || source.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
      }
      Button("取消") { reader.page = sourceReturn }.foregroundStyle(FolioColors.dim)
    }
    .fileImporter(isPresented: $pickingFile, allowedContentTypes: [.data], allowsMultipleSelection: true) { result in
      switch result {
      case .success(let files): importFiles = files
      case .failure(let error): reader.message = error.localizedDescription
      }
    }
  }

  private func openServerConnection(returningTo page: Page) {
    source = ""
    sourceReturn = page
    reader.page = .connect
  }

  private func startFileImport() {
    let files = importFiles
    reader.run {
      let scoped = files.filter { $0.startAccessingSecurityScopedResource() }
      defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }
      try await reader.importDictionary("importFiles", ["paths": files.map { $0.path }])
      importFiles = []
    }
  }

  private func addSource(_ action: String) {
    let address = source.trimmingCharacters(in: .whitespacesAndNewlines)
    reader.run {
      if action == "import" {
        try await reader.importDictionary(action, ["source": address])
      } else {
        try await reader.mutate(action, ["source": address])
        reader.page = sourceReturn == .settings ? .settings : .library
      }
      source = ""
    }
  }

  @ViewBuilder private func importFlow(_ page: Page) -> some View {
    VStack(alignment: .leading, spacing: 14) {
      pageHeading(page.rawValue)
      let titles = ["选择来源", "检查与索引", "完成"]
      HStack(spacing: 14) {
        ForEach(Array(titles.enumerated()), id: \.offset) { step, label in
          Label(label, systemImage: step == 0 || page == .importSuccess ? "checkmark.circle.fill" : "circle")
            .font(.caption.weight(.semibold))
            .foregroundStyle(step == 2 && page != .importSuccess ? FolioColors.dim : FolioColors.accent)
        }
      }
      Divider()
      if page == .importProgress {
        let progress = reader.importProgress
        let phase = progress?.phase ?? .checkingFiles
        let title: String = switch phase {
        case .checkingFiles: "正在检查文件"
        case .readingIndex: "正在读取词典索引"
        case .checkingIndex: "正在校验词典索引"
        case .registering: "正在注册词典"
        }
        if let progress, let total = progress.totalWords, total > 0 {
          ProgressView(value: Double(progress.checkedWords), total: Double(total)) {
            Text(title)
          } currentValueLabel: {
            Text("已校验 \(progress.checkedWords) / \(total) 个词头")
          }
        } else {
          ProgressView(title)
        }
        metadataRow("文件检查", phase == .checkingFiles ? "进行中" : "完成")
        metadataRow("读取与校验索引", phase == .checkingFiles ? "等待" : phase == .registering ? "完成" : "进行中")
        metadataRow("注册词典", phase == .registering ? "进行中" : "等待")
      } else if page == .importSuccess {
        Text(reader.importedBook.map { "\($0.name) 已就绪" } ?? "词典已就绪").font(.headline)
        Text("已完成文件检查和注册。").foregroundStyle(FolioColors.dim)
        if let stats = reader.importStatistics {
          metadataRow("词头", "\(stats.indexedWords) 个")
          metadataRow("资源", "\(stats.companionFiles) 个配套文件 · \(stats.audioArchives) 个 MDD · \(stats.archivedAudio) 条归档音频 · \(stats.looseAudio) 个外挂音频")
          metadataRow("内嵌资源", "CSS \(importSize(stats.embeddedCssBytes)) · JS \(importSize(stats.embeddedJsBytes))")
          metadataRow("总大小", importSize(stats.bytes))
        }
        HStack {
          if let book = reader.importedBook {
            Button("查看词典") { reader.showDictionary(book.id) }
            Button("开始查词") { reader.choose(book.id) }.buttonStyle(FolioPrimaryButtonStyle())
          }
          Button("返回词库") { reader.page = .library }
        }
      } else {
        Text("无法导入词典").font(.headline)
        if !reader.message.isEmpty { Text(reader.message).foregroundStyle(FolioColors.dim) }
        Button("重新导入", action: reader.retryImport).buttonStyle(FolioPrimaryButtonStyle())
        Button("返回词库") { reader.page = .library }
      }
    }
  }

  private func importSize(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .binary)
  }

  private var settings: some View {
    ScrollView {
      VStack(spacing: 10) {
        settingsRow("外观与主题", "跟随系统、浅色、深色") { reader.page = .appearance }
          .accessibilityIdentifier("settings-appearance")
        settingsRow("阅读偏好", "字号、行间距与词典样式", action: reader.openReadingPreferences)
          .accessibilityIdentifier("settings-reading")
        settingsRow("服务器连接", "管理远程词典来源") { openServerConnection(returningTo: .settings) }
          .accessibilityIdentifier("settings-connect")
        settingsRow("关于 Wikit", "版本、协议与项目说明") { reader.page = .about }
          .accessibilityIdentifier("settings-about")
      }
    }
  }

  private var moreTools: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 0) {
        pageHeading("笔记与设置入口").padding(.bottom, 25)
        toolRow("阅读笔记", "记录例句与自己的理解", .notes)
        toolRow("外观与阅读", "主题、文字大小、行距", .settings)
        toolRow("关于 Wikit", "版本与本地优先理念", .about)
        toolRow("开发预览", "查看词条渲染与资源错误", .preview)
      }
      .padding(.top, 14)
      .padding(.horizontal, 14)
    }
  }

  private func toolRow(_ title: String, _ description: String, _ destination: Page) -> some View {
    VStack(alignment: .leading, spacing: 0) {
      Button { reader.page = destination } label: {
        HStack {
          VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.subheadline.weight(.semibold))
            Text(description).font(.caption).foregroundStyle(FolioColors.dim)
          }
          Spacer()
          Label("打开", systemImage: "arrow.right").font(.caption)
            .padding(.horizontal, 10).padding(.vertical, 8)
            .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(FolioColors.line))
        }
        .padding(.vertical, 13).contentShape(Rectangle())
      }.buttonStyle(.plain).accessibilityLabel(title)
      Divider()
    }
  }

  private func settingsRow(_ title: String, _ description: String, action: @escaping () -> Void) -> some View {
    Button(action: action) {
      HStack(spacing: 16) {
        VStack(alignment: .leading, spacing: 4) {
          Text(title).fontWeight(.semibold)
          Text(description).font(.caption).foregroundStyle(FolioColors.dim)
        }
        Spacer()
        Image(systemName: "arrow.right").font(.caption).foregroundStyle(FolioColors.accent)
      }
      .padding(14)
      .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
      .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
    }
    .buttonStyle(.plain)
    .accessibilityLabel("\(title)，\(description)")
  }

  private var appearance: some View {
    VStack(alignment: .leading, spacing: 15) {
      pageHeading("外观")
      Text("显示模式").font(.subheadline.weight(.semibold))
      Picker("显示模式", selection: Binding(
        get: { reader.catalog.appearance },
        set: { value in reader.run { try await reader.mutate("appearance", ["appearance": value]) } }
      )) {
        Text("跟随系统").tag("system")
        Text("浅色").tag("light")
        Text("深色").tag("dark")
      }.pickerStyle(.segmented)
      Button("预览夜间词条") {
        reader.run {
          try await reader.mutate("appearance", ["appearance": "dark"])
          if reader.currentEntry == nil, let recent = reader.catalog.history.first {
            try await reader.lookup(recent.dictionary, recent.word)
          } else {
            reader.page = .search
          }
        }
      }.buttonStyle(.bordered)
        .disabled(reader.currentEntry == nil && reader.catalog.history.isEmpty)
      settingsBack
    }
  }

  private var about: some View {
    let details = [
      ("版本", Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""),
      ("平台", UIDevice.current.userInterfaceIdiom == .pad ? "iPadOS" : "iOS"),
      ("词典格式", "Wikit、MDX、StarDict、DICT、XDXF"),
      ("数据位置", "当前设备本地"),
      ("开源协议", "MIT"),
    ]
    return ScrollView {
      VStack(alignment: .leading, spacing: 14) {
        pageHeading("关于与版本")
        Text("本地优先的词典工具").foregroundStyle(FolioColors.dim)
        ForEach(details, id: \.0) { label, value in
          HStack(alignment: .firstTextBaseline) {
            Text(label).fontWeight(.medium)
            Spacer()
            Text(value).foregroundStyle(FolioColors.dim)
          }
        }
        Divider()
        Link("项目主页", destination: URL(string: "https://github.com/ikey4u/wikit")!)
        settingsBack
      }
    }
  }

  private var settingsBack: some View {
    Button {
      reader.page = .settings
    } label: {
      Text("返回设置")
        .frame(minHeight: 36)
        .contentShape(Rectangle())
    }
    .buttonStyle(.bordered)
    .accessibilityIdentifier("settings-back")
  }

  @ViewBuilder private func bookmarks(_ destination: Page) -> some View {
    let history = destination == .history
    let items = history ? reader.catalog.history : reader.catalog.favorites
    HStack(alignment: .firstTextBaseline) {
      if sizeClass == .regular { pageHeading(destination.rawValue) }
      Spacer()
      if history && !items.isEmpty {
        Button("清空历史", role: .destructive) { reader.page = .clearHistory }
          .buttonStyle(.bordered)
      }
    }
    if items.isEmpty {
      VStack(alignment: .leading, spacing: 10) {
        Text(history ? "暂无查词记录" : "还没有收藏的词条").fontWeight(.semibold)
        if !history {
          Text("收藏常用词条，便于回来复习。").foregroundStyle(FolioColors.dim)
        }
        Button("去查词") { reader.page = .search }.buttonStyle(.bordered)
      }
      .padding(.top, 10)
    } else {
      List {
        Section("词条") {
          ForEach(items, id: \.self) { item in
            Button { reader.run { try await reader.lookup(item.dictionary, item.word) } } label: {
              HStack {
                Text(item.word).font(.system(.body, design: .serif))
                Spacer()
                if let dictionary = reader.catalog.dictionaries.first(where: { $0.id == item.dictionary }) {
                  Text(dictionary.name).font(.caption).foregroundStyle(FolioColors.dim)
                }
                Image(systemName: "chevron.right").font(.caption2).foregroundStyle(FolioColors.dim)
              }
            }
            .listRowBackground(FolioColors.paper)
          }
        }
      }
      .listStyle(.plain)
    }
  }

  private var clearHistoryPage: some View {
    VStack(alignment: .leading, spacing: 14) {
      if sizeClass == .regular { pageHeading(Page.clearHistory.rawValue) }
      VStack(alignment: .leading, spacing: 13) {
        Text("清空这台设备的浏览记录？").font(.title3.weight(.semibold))
        Text("将移除全部浏览历史。已收藏的词条和笔记不会受影响。")
          .foregroundStyle(FolioColors.dim)
        metadataRow("范围", "当前设备")
        metadataRow("记录数", "\(reader.catalog.history.count) 条")
        metadataRow("可恢复性", "清空后不可恢复")
        HStack {
          Button("保留记录") { reader.page = .history }.buttonStyle(.bordered)
          Button("确认清空", role: .destructive) {
            reader.run {
              try await reader.mutate("clearHistory")
              reader.page = .history
            }
          }
          .buttonStyle(.bordered)
          .tint(FolioColors.warning)
          .foregroundStyle(FolioColors.warning)
          .disabled(reader.catalog.history.isEmpty)
        }
      }
      .padding(16)
      .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
      .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
    }
  }
}
