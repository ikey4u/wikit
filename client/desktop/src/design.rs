//! Wikit's application-owned color and type system, shared by native components.
use gpui_kit::component::{ActiveTheme, Icon, IconName, Theme};
use gpui_kit::*;

pub const SIDEBAR: f32 = 218.;

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Hsla,
    pub sidebar: Hsla,
    pub paper: Hsla,
    pub soft: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub tint: Hsla,
}

fn color(value: u32) -> Hsla {
    rgb(value).into()
}

impl Palette {
    pub fn get(cx: &App) -> Self {
        Self::for_mode(cx.theme().mode.is_dark())
    }

    fn for_mode(dark: bool) -> Self {
        let values = if dark {
            [
                0x1c211e, 0x171c19, 0x252d27, 0x2a322a, 0xe8eadf, 0xb1b9ad, 0xacb8ab, 0x414b41,
                0xafc9a7, 0x334234,
            ]
        } else {
            [
                0xfbfaf6, 0xf0f1e9, 0xfffefb, 0xf1f2e9, 0x252b27, 0x626b62, 0x5a675e, 0xd8dacf,
                0x345741, 0xdee5d6,
            ]
        };
        let [
            canvas,
            sidebar,
            paper,
            soft,
            ink,
            muted,
            faint,
            line,
            accent,
            tint,
        ] = values.map(color);
        Self {
            canvas,
            sidebar,
            paper,
            soft,
            ink,
            muted,
            faint,
            line,
            accent,
            tint,
        }
    }
}

pub fn apply(cx: &mut App) {
    let p = Palette::get(cx);
    let dark = cx.theme().mode.is_dark();
    Theme::update(cx, |theme| {
        // GPUI's rem-based controls use a 16px baseline; shell typography is
        // set explicitly so native fields and menus retain readable sizes.
        theme.font_size = px(16.);
        theme.radius = px(8.);
        theme.radius_lg = px(12.);
        theme.shadow = false;
        let c = &mut theme.colors;
        c.background = p.paper;
        c.foreground = p.ink;
        c.border = p.line;
        c.input = p.line;
        c.primary = p.accent;
        c.primary_hover = p.accent.opacity(0.88);
        c.primary_active = p.accent;
        c.primary_foreground = if dark {
            color(0x15251b)
        } else {
            color(0xffffff)
        };
        c.button_primary = c.primary;
        c.button_primary_hover = c.primary_hover;
        c.button_primary_active = c.primary_active;
        c.button_primary_foreground = c.primary_foreground;
        c.button = p.paper;
        c.button_foreground = p.ink;
        c.button_hover = p.soft;
        c.button_active = p.tint;
        c.secondary = p.soft;
        c.secondary_foreground = p.ink;
        c.secondary_hover = p.tint;
        c.button_secondary = p.soft;
        c.button_secondary_hover = p.tint;
        c.button_secondary_foreground = p.ink;
        c.accent = p.tint;
        c.accent_foreground = p.accent;
        c.muted = p.soft;
        c.muted_foreground = p.muted;
        c.ring = p.accent;
        c.selection = p.tint;
        c.sidebar = p.sidebar;
        c.sidebar_foreground = p.ink;
        c.sidebar_border = p.line;
        c.sidebar_accent = p.tint;
        c.sidebar_accent_foreground = p.accent;
        c.title_bar = p.sidebar;
        c.title_bar_border = p.line;
        c.popover = p.paper;
        c.popover_foreground = p.ink;
        c.list = p.paper;
        c.list_hover = p.soft;
        c.list_active = p.tint;
    });
}

pub fn icon(name: IconName, size: f32) -> Icon {
    Icon::new(name).size(px(size))
}

pub fn brand_mark(size: f32) -> Icon {
    Icon::default()
        .data(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 26"><path fill="currentColor" d="M5 4h5L6 25H1zm8 5h5l-3 16h-5zm9-8h5l-5 24h-5z"/></svg>"#)
        .size(px(size))
}

pub fn history_icon(size: f32) -> Icon {
    Icon::default().data(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11a9 9 0 1 1 2.3 7.1M3 4v7h7"/><path d="M12 7v5l3 2"/></svg>"#).size(px(size))
}

pub fn eyebrow(label: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .child(label.into())
}

pub fn heading(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    p: Palette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(p.muted)
                .child(subtitle.into()),
        )
}

pub fn keycap(label: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .h(px(22.))
        .px(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(p.line)
        .bg(p.paper)
        .text_size(px(10.))
        .text_color(p.faint)
        .child(label.into())
}

pub fn panel(p: Palette) -> Div {
    div()
        .bg(p.paper)
        .border_1()
        .border_color(p.line)
        .rounded(px(12.))
}
