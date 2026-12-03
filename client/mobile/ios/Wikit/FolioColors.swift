import SwiftUI
import UIKit

enum FolioColors {
  static let canvas = adaptive(0xfbfaf6, 0x1c211e)
  static let paper = adaptive(0xfffefb, 0x252d27)
  static let rail = adaptive(0xf0f1e9, 0x171c19)
  static let ink = adaptive(0x252b27, 0xe8eadf)
  static let dim = adaptive(0x626b62, 0xb1b9ad)
  static let edge = adaptive(0xa8b3a7, 0x758274)
  static let accent = adaptive(0x345741, 0xafc9a7)
  static let button = adaptive(0x31563e, 0xbdd6b6)
  static let buttonInk = adaptive(0xfffefb, 0x17251d)
  static let warning = adaptive(0xa54731, 0xf0a48b)
  static let line = adaptive(0xd8dacf, 0x414b41)
  static let selection = adaptive(0xdee5d6, 0x334234)
  static let onlineSpine = adaptive(0xa87948, 0xd0a272)
  static let spineLine = adaptive(0x8d9c87, 0x96a48b)
  static let tint = adaptive(0xf1f2e9, 0x2a322a)

  private static func adaptive(_ light: UInt32, _ dark: UInt32) -> Color {
    Color(UIColor { traits in
      let rgb = traits.userInterfaceStyle == .dark ? dark : light
      return UIColor(red: CGFloat((rgb >> 16) & 255) / 255,
                     green: CGFloat((rgb >> 8) & 255) / 255,
                     blue: CGFloat(rgb & 255) / 255, alpha: 1)
    })
  }
}

struct FolioPrimaryButtonStyle: ButtonStyle {
  @Environment(\.isEnabled) private var isEnabled

  func makeBody(configuration: Configuration) -> some View {
    configuration.label
      .font(.subheadline.weight(.medium))
      .foregroundStyle(isEnabled ? FolioColors.buttonInk : FolioColors.dim)
      .padding(.horizontal, 12)
      .frame(minHeight: 38)
      .background(
        isEnabled ? FolioColors.button.opacity(configuration.isPressed ? 0.8 : 1) : FolioColors.tint,
        in: RoundedRectangle(cornerRadius: 6)
      )
  }
}
