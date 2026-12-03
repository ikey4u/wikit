import SwiftUI

@MainActor
struct FolioSidebar: View {
  let page: Page
  let books: [Book]
  let selected: String
  let busy: Bool
  let navigate: (Page) -> Void
  let choose: (Book) -> Void

  private let destinations: [(Page, String)] = [
    (.search, "magnifyingglass"), (.favorites, "bookmark"),
    (.history, "clock.arrow.circlepath"), (.notes, "note.text"),
    (.library, "books.vertical")
  ]

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      Button { navigate(.search) } label: {
        HStack(spacing: 11) {
          HStack(alignment: .bottom, spacing: 3) {
            Rectangle().frame(width: 5, height: 21)
            Rectangle().frame(width: 5, height: 16)
            Rectangle().frame(width: 5, height: 24)
          }
          .transformEffect(CGAffineTransform(a: 1, b: 0, c: -0.16, d: 1, tx: 4, ty: 0))
          .foregroundStyle(FolioColors.accent)
          .accessibilityHidden(true)
          Text("Wikit")
            .font(.system(size: 35, weight: .bold, design: .serif).italic())
            .tracking(-2)
        }
      }
      .buttonStyle(.plain)
      .accessibilityLabel("Wikit 首页")
      .padding(.leading, 9)
      .padding(.top, 15)
      .padding(.bottom, 33)

      ScrollView {
        VStack(alignment: .leading, spacing: 3) {
          ForEach(destinations, id: \.0) { destination in
            navigationRow(destination.0, symbol: destination.1)
          }
          VStack(alignment: .leading, spacing: 0) {
            Rectangle().fill(FolioColors.line).frame(height: 1)
              .padding(.bottom, 17)
            Text("我的词典")
              .font(.system(size: 12, weight: .semibold))
              .foregroundStyle(FolioColors.dim)
              .accessibilityAddTraits(.isHeader)
              .accessibilityIdentifier("sidebar-dictionaries")
              .padding(.horizontal, 5)
              .padding(.bottom, 7)
            ForEach(books) { book in dictionaryRow(book) }
            Button { navigate(.addSource) } label: {
              Label("添加词典", systemImage: "plus")
                .font(.system(size: 12))
                .foregroundStyle(FolioColors.dim)
                .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
                .padding(.horizontal, 5)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("sidebar-add-dictionary")
          }
          .padding(.horizontal, 6)
          .padding(.top, 21)
        }
      }
      Rectangle().fill(FolioColors.line).frame(height: 1)
      HStack(spacing: 2) {
        navigationRow(.settings, symbol: "slider.horizontal.3")
        Button { navigate(.more) } label: {
          Image(systemName: "square.grid.2x2")
            .font(.system(size: 16))
            .frame(width: 40, height: 40)
            .background(page == .more ? FolioColors.selection : .clear, in: RoundedRectangle(cornerRadius: 5))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Page.more.rawValue)
        .accessibilityIdentifier("sidebar-more")
      }
      .padding(.top, 8)
    }
    .padding(.horizontal, 11)
    .padding(.bottom, 10)
    .foregroundStyle(FolioColors.ink)
    .background(FolioColors.rail.ignoresSafeArea(edges: [.top, .bottom]))
    .overlay(alignment: .trailing) {
      Rectangle().fill(FolioColors.line).frame(width: 1).ignoresSafeArea(edges: [.top, .bottom])
    }
  }

  private func navigationRow(_ destination: Page, symbol: String) -> some View {
    let active = destination == page
      || (destination == .library && [.dictionary, .addSource, .importFile, .download, .connect, .importProgress, .importSuccess,
        .importError, .preview, .more].contains(page))
      || (destination == .notes && [.noteDetail, .noteEditor, .legacyNotes].contains(page))
      || (destination == .history && page == .clearHistory)
      || (destination == .settings && [.readingPreferences, .appearance, .about].contains(page))
    return Button { navigate(destination) } label: {
      HStack(spacing: 12) {
        Image(systemName: symbol).frame(width: 20)
        Text(destination.rawValue).fontWeight(active ? .semibold : .regular)
        Spacer(minLength: 0)
      }
      .font(.system(size: 14))
      .foregroundStyle(active ? FolioColors.accent : FolioColors.ink)
      .padding(.horizontal, 10)
      .frame(minHeight: 40)
      .background(active ? FolioColors.selection : .clear, in: RoundedRectangle(cornerRadius: 5))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .accessibilityAddTraits(active ? .isSelected : [])
  }

  private func dictionaryRow(_ book: Book) -> some View {
    let online = book.server != nil
    let active = book.id == selected
    let source = online ? "在线" : "本地"
    return Button { choose(book) } label: {
      HStack(spacing: 8) {
        HStack(spacing: 2) {
          Rectangle().fill(online ? FolioColors.onlineSpine : FolioColors.accent).frame(width: 3)
          Rectangle().fill(FolioColors.spineLine).frame(width: 1)
        }
        .frame(height: 15)
        Text(book.name)
          .fontWeight(active ? .semibold : .regular)
          .lineLimit(1)
        Spacer(minLength: 0)
        if online {
          Image(systemName: "globe").font(.system(size: 11))
            .foregroundStyle(FolioColors.dim)
        }
      }
      .font(.system(size: 12))
      .padding(.horizontal, 5)
      .frame(minHeight: 38)
      .background(active ? FolioColors.selection : .clear, in: RoundedRectangle(cornerRadius: 5))
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain)
    .disabled(busy)
    .accessibilityLabel("\(book.name) · \(source)")
    .accessibilityHint(Text(book.server ?? ""))
    .accessibilityAddTraits(active ? .isSelected : [])
    .accessibilityIdentifier(online ? "sidebar-online-dictionary" : "sidebar-local-dictionary")
  }
}
