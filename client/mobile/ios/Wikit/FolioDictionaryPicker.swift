import SwiftUI

@MainActor
struct FolioDictionaryPicker: View {
  let books: [Book]
  let selected: String
  let close: () -> Void
  let choose: (Book) -> Void
  let add: () -> Void

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      HStack {
        Text("选择词典").font(.system(size: 20, weight: .semibold))
          .accessibilityAddTraits(.isHeader)
        Spacer()
        Button(action: close) {
          Image(systemName: "xmark").frame(width: 44, height: 44)
        }
        .accessibilityLabel("关闭")
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 0) {
          ForEach([false, true], id: \.self) { online in
            let group = books.filter { ($0.server != nil) == online }
            if !group.isEmpty {
              Text(online ? "在线词典" : "本地词典")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(FolioColors.accent)
                .padding(.top, 14)
                .padding(.bottom, 5)
                .accessibilityAddTraits(.isHeader)
              ForEach(group) { book in
                dictionary(book)
                Divider()
              }
            }
          }
          Button(action: add) {
            Label("添加词典…", systemImage: "plus")
              .font(.system(size: 14, weight: .semibold))
              .foregroundStyle(FolioColors.accent)
              .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
              .contentShape(Rectangle())
          }
          .accessibilityIdentifier("dictionary-picker-add")
        }
      }
    }
    .buttonStyle(.plain)
    .padding(.horizontal, 22)
    .padding(.top, 16)
    .padding(.bottom, 16)
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    .foregroundStyle(FolioColors.ink)
    .background(FolioColors.paper.ignoresSafeArea())
  }

  private func dictionary(_ book: Book) -> some View {
    let active = selected == book.id
    return Button { choose(book) } label: {
      HStack(spacing: 12) {
        Image(systemName: book.server == nil ? "internaldrive" : "globe")
          .foregroundStyle(FolioColors.accent)
          .frame(width: 20)
        VStack(alignment: .leading, spacing: 3) {
          HStack(spacing: 6) {
            Text(book.name).fontWeight(.medium)
            if active {
              Image(systemName: "checkmark").font(.caption.weight(.semibold))
                .foregroundStyle(FolioColors.accent)
            }
          }
          Text(book.server ?? "本机文件").font(.caption)
            .foregroundStyle(FolioColors.dim).lineLimit(1)
        }
        Spacer(minLength: 8)
        Image(systemName: "chevron.right").font(.caption2).foregroundStyle(FolioColors.dim)
      }
      .frame(minHeight: 54)
      .contentShape(Rectangle())
    }
    .accessibilityLabel(book.server.map { "\(book.name) · \($0)" } ?? book.name)
    .accessibilityAddTraits(active ? .isSelected : [])
  }
}
