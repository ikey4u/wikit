import SwiftUI

@MainActor
struct FolioReadingPages: View {
  @ObservedObject var reader: Reader
  private enum NoteField: Hashable { case title, text }
  @FocusState private var noteFocus: NoteField?

  var body: some View {
    switch reader.page {
    case .notes: directory
    case .noteDetail: detail
    case .noteEditor: editor
    case .legacyNotes: legacy
    case .readingPreferences: reading
    default: EmptyView()
    }
  }

  private func heading(_ title: String) -> some View {
    Text(title).font(.system(size: 28, weight: .semibold, design: .serif))
      .frame(maxWidth: .infinity, alignment: .leading)
      .accessibilityAddTraits(.isHeader)
  }

  private var directory: some View {
    VStack(alignment: .leading, spacing: 14) {
      HStack {
        heading("笔记")
        Button { reader.editNote() } label: { Label("新建", systemImage: "plus") }
          .buttonStyle(FolioPrimaryButtonStyle())
          .accessibilityIdentifier("create-word-note")
      }
      if reader.catalog.wordNotes.isEmpty && reader.catalog.notes.isEmpty {
        Text("暂无笔记").foregroundStyle(FolioColors.dim)
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 0) {
          ForEach(reader.catalog.wordNotes) { note in
            Button { reader.showNote(note) } label: {
              HStack(spacing: 12) {
                Image(systemName: "note.text").foregroundStyle(FolioColors.accent)
                VStack(alignment: .leading, spacing: 4) {
                  Text(note.title).fontWeight(.semibold)
                  Text(note.text).font(.caption).foregroundStyle(FolioColors.dim).lineLimit(2)
                }
                Spacer(minLength: 6)
                Image(systemName: "chevron.right").font(.caption2).foregroundStyle(FolioColors.dim)
              }.frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 12).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("word-note-\(note.id)")
            Divider()
          }
          if !reader.catalog.notes.isEmpty {
            Button("旧版笔记") { reader.page = .legacyNotes }
              .padding(.vertical, 12)
          }
        }
      }
    }
    .padding(.top, 12)
  }

  @ViewBuilder private var detail: some View {
    if let note = reader.wordNote {
      HStack {
        heading("词条笔记")
        Button("编辑") { reader.editNote(note) }.buttonStyle(.bordered)
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 14) {
          Text(note.title).font(.title2.weight(.semibold))
          Text(note.text).textSelection(.enabled)
          if let entry = note.entry {
            let available = reader.catalog.dictionaries.contains { $0.id == entry.dictionary }
            Button("打开词条") {
              reader.run { try await reader.lookup(entry.dictionary, entry.word) }
            }.buttonStyle(.bordered).disabled(!available)
            if !available { Text("词典来源暂不可用").foregroundStyle(FolioColors.dim) }
          }
        }.frame(maxWidth: .infinity, alignment: .leading)
      }
      Button("返回笔记") { reader.page = .notes }.foregroundStyle(FolioColors.dim)
    } else {
      Button("返回笔记") { reader.page = .notes }
    }
  }

  private var editor: some View {
    VStack(alignment: .leading, spacing: 12) {
      HStack {
        heading("编辑笔记")
        if noteFocus != nil {
          Button("完成输入") { noteFocus = nil }.fixedSize()
        }
      }
      Text("标题").font(.caption.weight(.semibold))
      TextField("标题", text: $reader.noteTitle).textFieldStyle(.roundedBorder)
        .focused($noteFocus, equals: .title)
        .accessibilityIdentifier("word-note-title")
      Text("笔记").font(.caption.weight(.semibold))
      TextEditor(text: $reader.noteText)
        .focused($noteFocus, equals: .text)
        .accessibilityLabel("笔记内容")
        .accessibilityIdentifier("word-note-text")
        .frame(height: 160)
        .padding(5)
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
      HStack {
        Button("取消") {
          noteFocus = nil
          reader.cancelNote()
        }
        Button("保存笔记") {
          noteFocus = nil
          reader.saveWordNote()
        }
          .buttonStyle(FolioPrimaryButtonStyle())
          .disabled(reader.noteTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || reader.noteText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
      }
    }
    .padding(.top, 12)
    .frame(maxHeight: .infinity, alignment: .topLeading)
  }

  private var legacy: some View {
    VStack(alignment: .leading, spacing: 12) {
      heading("旧版笔记")
      TextEditor(text: $reader.notes).accessibilityLabel("旧版笔记内容")
        .padding(5).overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
      HStack {
        Button("返回笔记") { reader.page = .notes }
        Spacer()
        Button("保存笔记") {
          reader.run { try await reader.mutate("saveNotes", ["notes": reader.notes]) }
        }.buttonStyle(FolioPrimaryButtonStyle())
      }
    }
  }

  private var reading: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 15) {
        heading("阅读偏好")
        readingField("正文字号", identifier: "reading-font-size", selection: $reader.readingDraft.fontSize,
                     options: [(17, "标准 · 17px"), (19, "较大 · 19px"), (22, "最大 · 22px")])
        readingField("行间距", identifier: "reading-line-spacing", selection: $reader.readingDraft.lineSpacing,
                     options: [(18, "舒适 · 1.8"), (15, "紧凑 · 1.5"), (20, "宽松 · 2.0")])
        Divider()
        Toggle("保留词典原始样式", isOn: $reader.readingDraft.preserveDictionaryStyle)
        Text("优先加载词典自带样式和资源。").font(.caption).foregroundStyle(FolioColors.dim)
        Toggle("显示双语例句", isOn: $reader.readingDraft.bilingualExamples)
        Text("适用于明确标记译文的词典。").font(.caption).foregroundStyle(FolioColors.dim)
        VStack(alignment: .leading, spacing: 8) {
          Text("阅读效果预览").font(.caption.weight(.semibold)).foregroundStyle(FolioColors.dim)
          Text("serendipity").font(.system(size: 30, weight: .semibold, design: .serif))
          Text("不期而遇的美好。\n每一个词，都是通向世界的一扇窗。")
            .font(.system(size: CGFloat(reader.readingDraft.fontSize)))
            .lineSpacing(CGFloat(reader.readingDraft.lineSpacing - 10))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(FolioColors.line))
        HStack {
          Spacer()
          Button("取消") { reader.page = .settings }
          Button("保存阅读偏好") { reader.saveReadingPreferences() }
            .buttonStyle(FolioPrimaryButtonStyle())
        }
      }.padding(.vertical, 10)
    }
  }

  private func readingField(_ title: String, identifier: String, selection: Binding<Int>,
                            options: [(value: Int, title: String)]) -> some View {
    VStack(alignment: .leading, spacing: 6) {
      Text(title).font(.subheadline.weight(.semibold)).accessibilityHidden(true)
      Menu {
        Picker(title, selection: selection) {
          ForEach(options.indices, id: \.self) { index in
            Text(options[index].title).tag(options[index].value)
          }
        }
      } label: {
        HStack {
          Text(options.first { $0.value == selection.wrappedValue }?.title ?? title)
          Spacer()
          Image(systemName: "chevron.down").font(.caption.weight(.semibold))
        }
        .foregroundStyle(FolioColors.ink)
        .padding(.horizontal, 12)
        .frame(minHeight: 44)
        .contentShape(Rectangle())
        .background(FolioColors.paper, in: RoundedRectangle(cornerRadius: 6))
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(FolioColors.line))
      }
      .accessibilityLabel(title)
      .accessibilityValue(options.first { $0.value == selection.wrappedValue }?.title ?? "")
      .accessibilityIdentifier(identifier)
    }
  }
}
