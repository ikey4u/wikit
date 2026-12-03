use super::*;
use crate::design::{self, Palette, eyebrow, heading, icon, panel};
use gpui_kit::component::{
    Disableable, IconName, Selectable, Sizable, TitleBar,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    h_flex,
    input::Input,
    select::Select,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;

/// One column for every page, so content keeps its left edge when switching.
const COLUMN: f32 = 1180.;

impl Page {
    fn icon(self) -> IconName {
        match self {
            Self::Search => IconName::Search,
            Self::Favorites => IconName::Star,
            Self::History | Self::ClearHistory => IconName::Redo2,
            Self::Notes => IconName::FileText,
            Self::Library
            | Self::DictionaryDetails
            | Self::AddSource
            | Self::ImportFile
            | Self::Download
            | Self::Connect
            | Self::ImportProgress
            | Self::ImportSuccess
            | Self::ImportError => IconName::FolderClosed,
            Self::Preview => IconName::SquareTerminal,
            Self::Settings | Self::Appearance | Self::About | Self::Shortcuts => IconName::Settings,
            Self::ReadingPreferences => IconName::BookOpen,
        }
    }
}

fn quiet_button(
    id: impl Into<ElementId>,
    name: &'static str,
    glyph: IconName,
    p: Palette,
    cx: &App,
) -> Button {
    Button::new(id)
        .icon(icon(glyph, 16.))
        .tooltip(name)
        .accessibility_label(name)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(p.paper.opacity(0.))
                .foreground(p.muted)
                .hover(p.soft)
                .active(p.tint),
        )
        .size(px(32.))
        .rounded(px(8.))
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Centre a page in a column of at most `width` points.
fn column(width: f32, child: impl IntoElement) -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .w_full()
        .justify_center()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .max_w(px(width))
                .child(child),
        )
}

impl Wikit {
    fn sidebar(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut nav = v_flex().gap(px(2.));
        for page in [
            Page::Search,
            Page::Favorites,
            Page::History,
            Page::Notes,
            Page::Library,
        ] {
            nav = nav.child(self.nav_item(page, compact, cx));
        }
        let mut tools = v_flex().gap(px(2.));
        tools = tools.child(self.nav_item(Page::Preview, compact, cx));
        tools = tools.child(self.nav_item(Page::Settings, compact, cx));
        v_flex()
            .w(px(if compact { 60. } else { design::SIDEBAR }))
            .flex_shrink_0()
            .h_full()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.line)
            .px(px(if compact { 8. } else { 12. }))
            .pb(px(16.))
            .child(
                h_flex()
                    .px(px(12.))
                    .pt(px(20.))
                    .pb(px(24.))
                    .gap(px(10.))
                    .items_center()
                    .child(design::brand_mark(if compact { 22. } else { 26. }).text_color(p.accent))
                    .when(!compact, |row| {
                        row.child(
                            div()
                                .font_family(if cfg!(target_os = "linux") {
                                    "Liberation Serif"
                                } else {
                                    "Georgia"
                                })
                                .text_size(px(35.))
                                .italic()
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.ink)
                                .child("Wikit"),
                        )
                    }),
            )
            .child(nav)
            .when(!compact, |rail| rail.child(self.sidebar_dictionaries(cx)))
            .child(div().flex_1())
            .child(div().mx(px(12.)).my(px(16.)).h(px(1.)).bg(p.line))
            .child(tools)
            .into_any_element()
    }

    fn sidebar_dictionaries(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut books = v_flex()
            .id("sidebar-dictionaries")
            .min_h_0()
            .overflow_y_scroll();

        for book in &self.data.dictionaries {
            let id = book.id.clone();
            let active = self.selected == book.id;
            let online = book.server.is_some();
            let source = if online { "在线" } else { "本地" };
            let label = format!("{} · {source}", book.name);
            let spine = if online {
                rgb(0xa87948).into()
            } else {
                p.accent
            };

            books = books.child(
                Button::new(SharedString::from(format!("sidebar-dictionary-{id}")))
                    .tooltip(label.clone())
                    .accessibility_label(label)
                    .selected(active)
                    .disabled(self.busy)
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .color(if active { p.tint } else { p.sidebar })
                            .foreground(p.ink)
                            .hover(p.soft)
                            .active(p.tint),
                    )
                    .w_full()
                    .h(px(38.))
                    .rounded(px(5.))
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.))
                            .child(div().w(px(3.)).h(px(15.)).flex_shrink_0().bg(spine))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .when(active, |name| name.font_weight(FontWeight::SEMIBOLD))
                                    .child(book.name.clone()),
                            )
                            .when(online, |row| {
                                row.child(icon(IconName::Globe, 13.).text_color(p.muted))
                            }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_dictionary(id.clone(), window, cx);
                    })),
            );
        }

        v_flex()
            .min_h_0()
            .mx(px(6.))
            .mt(px(24.))
            .pt(px(16.))
            .border_t_1()
            .border_color(p.line)
            .child(div().pl(px(5.)).pb(px(6.)).child(eyebrow("我的词典", p)))
            .child(books)
            .child(
                Button::new("sidebar-add-dictionary")
                    .ghost()
                    .w_full()
                    .h(px(38.))
                    .accessibility_label("添加词典")
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .gap(px(8.))
                            .text_color(p.muted)
                            .text_size(px(12.))
                            .child(icon(IconName::Plus, 15.))
                            .child("添加词典"),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::AddSource, cx))),
            )
            .into_any_element()
    }

    fn nav_item(&self, page: Page, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let active = self.page == page
            || (page == Page::History && self.page == Page::ClearHistory)
            || (page == Page::Library
                && matches!(
                    self.page,
                    Page::DictionaryDetails
                        | Page::AddSource
                        | Page::ImportFile
                        | Page::Download
                        | Page::Connect
                        | Page::ImportProgress
                        | Page::ImportSuccess
                        | Page::ImportError
                ))
            || (page == Page::Settings
                && matches!(
                    self.page,
                    Page::Appearance | Page::About | Page::ReadingPreferences | Page::Shortcuts
                ));
        let count = match page {
            Page::Favorites => self.data.favorites.len(),
            Page::History => self.data.history.len(),
            Page::Library => self.data.dictionaries.len(),
            _ => 0,
        };
        Button::new(page.label())
            .h(px(38.))
            .w_full()
            .px(px(12.))
            .rounded(px(8.))
            .accessibility_label(page.label())
            .tooltip(page.label())
            .selected(active)
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(if active { p.tint } else { p.sidebar })
                    .foreground(if active { p.accent } else { p.ink })
                    .hover(if active { p.tint } else { p.soft })
                    .active(p.tint),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(11.))
                    .items_center()
                    .child(
                        if page == Page::History {
                            design::history_icon(17.)
                        } else {
                            icon(page.icon(), 17.)
                        }
                        .text_color(if active {
                            p.accent
                        } else {
                            p.muted
                        }),
                    )
                    .when(!compact, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                                .child(page.label()),
                        )
                    })
                    .when(!compact && count > 0, |row| {
                        row.child(
                            div()
                                .text_size(px(11.))
                                .text_color(p.faint)
                                .child(count.to_string()),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx)))
            .into_any_element()
    }

    fn titlebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let dark = cx.theme().mode.is_dark();
        TitleBar::new()
            .h(px(40.))
            .bg(p.sidebar)
            .child(
                h_flex()
                    .w_full()
                    .pr(px(10.))
                    .items_center()
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .when(self.page != Page::Search, |label| {
                                label.child(self.page.label())
                            }),
                    )
                    .child(div().flex_1())
                    .child(
                        quiet_button(
                            "toggle-theme",
                            if dark {
                                "Use light appearance"
                            } else {
                                "Use dark appearance"
                            },
                            if dark { IconName::Sun } else { IconName::Moon },
                            p,
                            cx,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.request::<serde_json::Value>(
                                    Request::Appearance {
                                        appearance: if dark { "light" } else { "dark" }.into(),
                                    },
                                    window,
                                    cx,
                                    |_, _, _, _| {},
                                );
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The single empty-state vocabulary: a tinted glyph, a sentence and one action.
    fn empty_state(
        &self,
        glyph: IconName,
        title: &'static str,
        detail: &'static str,
        action: Option<Button>,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = Palette::get(cx);
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(60.))
                    .mb(px(6.))
                    .rounded_full()
                    .bg(p.tint)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, 26.).text_color(p.accent)),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(360.))
                    .text_center()
                    .text_size(px(13.))
                    .line_height(relative(1.6))
                    .text_color(p.muted)
                    .child(detail),
            )
            .when_some(action, |state, action| {
                state.child(div().pt(px(8.)).child(action))
            })
    }

    fn search_content(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        if self.data.dictionaries.is_empty() {
            let action = Button::new("setup")
                .label("添加词典")
                .icon(IconName::Plus)
                .primary()
                .h(px(36.))
                .px(px(16.))
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::AddSource, cx)));
            return self
                .empty_state(
                    IconName::BookOpen,
                    "Open a dictionary",
                    "Import a dictionary file or connect to a Wikit server to start looking up words.",
                    Some(action),
                    cx,
                )
                .into_any_element();
        }
        let wide = window.viewport_size().width >= px(980.);
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let has_query = !self.search.read(cx).value().trim().is_empty();
        let search_box = h_flex()
            .flex_1()
            .min_w_0()
            .max_w(px(544.))
            .h(px(46.))
            .pl(px(14.))
            .pr(px(4.))
            .gap(px(4.))
            .items_center()
            .rounded(px(8.))
            .bg(p.paper)
            .border_1()
            .border_color(if focused {
                p.accent
            } else if cx.theme().mode.is_dark() {
                rgb(0x758274).into()
            } else {
                rgb(0xa8b3a7).into()
            })
            .child(icon(IconName::Search, 17.).text_color(p.muted))
            .child(
                div().flex_1().child(
                    Input::new(&self.search)
                        .large()
                        .appearance(false)
                        .bordered(false)
                        .h(px(40.))
                        .disabled(self.busy),
                ),
            )
            .when(has_query || self.definition.is_some(), |row| {
                row.child(
                    quiet_button("clear-search", "Clear search", IconName::Close, p, cx).on_click(
                        cx.listener(|this, _, window, cx| this.close_reading(window, cx)),
                    ),
                )
            })
            .child(
                Button::new("lookup")
                    .label("查词")
                    .h(px(38.))
                    .px(px(13.))
                    .rounded(px(5.))
                    .primary()
                    .disabled(!has_query || self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.lookup(None, window, cx))),
            );
        let source_label = self
            .data
            .dictionaries
            .iter()
            .find(|d| d.id == self.selected)
            .map(|book| {
                if book.server.is_some() {
                    "选择词典 · 在线"
                } else {
                    "选择词典 · 本地"
                }
            })
            .unwrap_or("选择词典");
        let picker = v_flex()
            .gap(px(2.))
            .w(px(if wide { 202. } else { 228. }))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(source_label),
            )
            .child(
                Select::new(&self.dictionary_picker)
                    .id("dictionary-picker")
                    .small()
                    .placeholder("选择词典")
                    .search_placeholder("查找词典…")
                    .accessibility_label("选择词典")
                    .menu_width(px(380.))
                    .menu_max_h(px(320.))
                    .disabled(self.busy),
            );
        let mut toolbar = h_flex().h(px(34.)).gap(px(4.)).items_center();
        if self.definition.is_some() && self.trail.len() > 1 {
            toolbar = toolbar
                .child(
                    quiet_button("previous", "Previous word", IconName::ChevronLeft, p, cx)
                        .disabled(self.busy || self.trail.is_empty() || self.position == 0)
                        .on_click(cx.listener(|this, _, window, cx| this.browse(-1, window, cx))),
                )
                .child(
                    quiet_button("next", "Next word", IconName::ChevronRight, p, cx)
                        .disabled(
                            self.busy
                                || self.trail.is_empty()
                                || self.position + 1 >= self.trail.len(),
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.browse(1, window, cx))),
                )
                .child(div().w(px(6.)));
        }
        let mut toolbar = h_flex()
            .items_center()
            .gap(px(4.))
            .child(picker)
            .child(
                quiet_button(
                    "manage-dictionaries",
                    "Add or manage dictionaries",
                    IconName::Plus,
                    p,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::AddSource, cx))),
            )
            .when(!wide, |row| row.child(div().flex_1()))
            .child(toolbar);
        if self.busy {
            toolbar = toolbar.child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child("正在查词…"),
            );
        } else if let Some(definition) = &self.definition {
            let saved = self
                .data
                .favorites
                .iter()
                .any(|b| b.dictionary == definition.dictionary && b.word == definition.word);
            let (dictionary, word) = (definition.dictionary.clone(), definition.word.clone());
            if definition.count > 0 && definition.candidates.is_empty() {
                toolbar = toolbar.child(
                    quiet_button("write-word-note", "写笔记", IconName::FileText, p, cx).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_word_note(None, true, window, cx);
                        }),
                    ),
                );
                toolbar = toolbar.child(
                    Button::new("favorite")
                        .small()
                        .ghost()
                        .icon(if saved {
                            IconName::StarFill
                        } else {
                            IconName::Star
                        })
                        .accessibility_label(if saved {
                            "Remove from favorites"
                        } else {
                            "Save word"
                        })
                        .tooltip(if saved {
                            "Remove from favorites"
                        } else {
                            "Save word"
                        })
                        .text_color(if saved { p.accent } else { p.muted })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.request::<serde_json::Value>(
                                Request::Favorite {
                                    dictionary: dictionary.clone(),
                                    word: word.clone(),
                                },
                                window,
                                cx,
                                move |this, _, window, cx| {
                                    this.flash(
                                        if saved {
                                            "Removed from favorites"
                                        } else {
                                            "Saved to favorites"
                                        },
                                        window,
                                        cx,
                                    )
                                },
                            );
                        })),
                );
            }
        }
        let body = match &self.definition {
            None if self.failed_lookup.is_some() => self.lookup_error(cx).into_any_element(),
            Some(definition) if !definition.candidates.is_empty() => {
                let mut rows = v_flex().gap(px(2.));
                for (index, candidate) in definition.candidates.iter().enumerate() {
                    let bookmark = Bookmark {
                        dictionary: definition.dictionary.clone(),
                        word: candidate.word.clone(),
                    };
                    rows = rows.child(
                        Button::new(("lookup-candidate", index))
                            .ghost()
                            .w_full()
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.lookup_entry(Some(bookmark.clone()), true, window, cx);
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(px(10.))
                                    .justify_between()
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(candidate.word.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(p.muted)
                                                    .text_ellipsis()
                                                    .child(candidate.excerpt.clone()),
                                            ),
                                    )
                                    .child(icon(IconName::ChevronRight, 15.).text_color(p.muted)),
                            ),
                    );
                }
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(10.))
                    .child(heading("查询结果", "当前词典", p))
                    .child(
                        div()
                            .id("lookup-candidates")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(rows),
                    )
                    .into_any_element()
            }
            Some(definition) if definition.count == 0 => {
                let action = Button::new("no-result-library")
                    .label("管理词典")
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Library, cx)));
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(self.empty_state(
                        IconName::Search,
                        "没有找到词条",
                        "请检查拼写，或选择另一部词典。",
                        Some(action),
                        cx,
                    ))
                    .into_any_element()
            }
            Some(_) => div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(self.html_area())
                .into_any_element(),
            None => self.recent(cx),
        };
        let controls = if wide {
            h_flex()
                .items_center()
                .gap(px(18.))
                .child(search_box)
                .child(toolbar)
        } else {
            v_flex()
                .gap(px(4.))
                .child(h_flex().child(search_box))
                .child(toolbar)
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .gap(px(16.))
            .child(controls)
            .child(div().h(px(1.)).bg(p.line))
            .child(body)
            .into_any_element()
    }

    fn lookup_error(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let (bookmark, exact) = self.failed_lookup.clone().expect("failed lookup");
        let server = self
            .data
            .dictionaries
            .iter()
            .find(|book| book.id == bookmark.dictionary)
            .and_then(|book| book.server.as_deref());
        let local = self
            .data
            .dictionaries
            .iter()
            .find(|book| book.server.is_none())
            .map(|book| book.id.clone());
        let title = match server {
            Some(_) if self.error.contains("timed out") => "在线词典连接超时",
            Some(_) => "暂时无法访问在线词典",
            None => "查词失败",
        };
        let explanation = server.map_or_else(
            || self.error.clone(),
            |server| format!("无法访问 {server}。查询词已保留。"),
        );
        v_flex()
            .flex_1()
            .gap(px(14.))
            .pt(px(21.))
            .px(px(12.))
            .child(
                div()
                    .text_size(px(34.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(p.muted).child(explanation))
            .child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        Button::new("retry-lookup")
                            .primary()
                            .label("重试")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.lookup_entry(Some(bookmark.clone()), exact, window, cx);
                            })),
                    )
                    .when_some(local.filter(|_| server.is_some()), |row, dictionary| {
                        row.child(Button::new("lookup-local").label("换用本地词典").on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.choose_dictionary(dictionary.clone(), window, cx);
                            }),
                        ))
                    })
                    .when(server.is_some(), |row| {
                        row.child(Button::new("lookup-connection").label("连接设置").on_click(
                            cx.listener(|this, _, _, cx| this.navigate(Page::Connect, cx)),
                        ))
                    }),
            )
    }

    /// Offer previous lookups when the user has a history.
    fn recent(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        if self.data.history.is_empty() {
            return div().flex_1().into_any_element();
        }
        let recent: Vec<Bookmark> = self.data.history.iter().take(8).cloned().collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .pt(px(10.))
            .gap(px(10.))
            .child(eyebrow("RECENT", p).px(px(4.)))
            .child(self.word_list("recent", &recent, cx))
            .into_any_element()
    }

    fn word_list(&self, id: &'static str, entries: &[Bookmark], cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let mut list = v_flex();
        let last = entries.len().saturating_sub(1);
        for (index, bookmark) in entries.iter().enumerate() {
            let bookmark = bookmark.clone();
            list = list.child(
                Button::new((id, index))
                    .ghost()
                    .h(px(58.))
                    .w_full()
                    .px(px(18.))
                    .rounded(px(0.))
                    .accessibility_label(format!("Look up {}", bookmark.word))
                    .when(index != last, |row| row.border_b_1().border_color(p.line))
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(14.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.ink)
                                            .child(bookmark.word.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(p.muted)
                                            .text_ellipsis()
                                            .child(self.dictionary_name(&bookmark.dictionary)),
                                    ),
                            )
                            .child(icon(IconName::ChevronRight, 15.).text_color(p.faint)),
                    )
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.lookup(Some(bookmark.clone()), window, cx)
                    })),
            );
        }
        panel(p).overflow_hidden().child(list)
    }

    fn html_area(&self) -> AnyElement {
        let browser = self.browser.clone();
        div()
            .flex_1()
            .h_full()
            .w_full()
            .min_h(px(180.))
            .child(
                canvas(
                    move |bounds, window, _| browser.layout(bounds, window.scale_factor()),
                    |_, _, _, _| {},
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn collection(&self, favorites: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let entries = if favorites {
            &self.data.favorites
        } else {
            &self.data.history
        };
        let header = h_flex()
            .justify_between()
            .items_end()
            .child(heading(
                if favorites { "Favorites" } else { "History" },
                if entries.is_empty() {
                    String::new()
                } else if favorites {
                    plural(entries.len(), "saved word", "saved words")
                } else {
                    plural(entries.len(), "word looked up", "words looked up")
                },
                p,
            ))
            .when(!favorites && !entries.is_empty(), |header| {
                header.child(
                    Button::new("clear-history")
                        .small()
                        .ghost()
                        .label("清空历史")
                        .text_color(p.muted)
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate(Page::ClearHistory, cx);
                        })),
                )
            });
        let body = if entries.is_empty() {
            let has_dictionaries = !self.data.dictionaries.is_empty();
            let action = Button::new("collection-action")
                .label(if has_dictionaries {
                    "Look up a word"
                } else {
                    "添加词典"
                })
                .primary()
                .on_click(cx.listener(move |this, _, window, cx| {
                    if has_dictionaries {
                        this.focus_search(window, cx)
                    } else {
                        this.navigate(Page::Library, cx)
                    }
                }));
            self.empty_state(
                if favorites {
                    IconName::Star
                } else {
                    IconName::BookOpen
                },
                if favorites {
                    "Keep a word close"
                } else {
                    "A fresh page"
                },
                if favorites {
                    "Save a word while reading its definition. It waits for you here."
                } else {
                    "Words you look up appear here, ready to revisit."
                },
                Some(action),
                cx,
            )
            .into_any_element()
        } else {
            div()
                .id("collection-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(self.word_list(if favorites { "favorite" } else { "history" }, entries, cx))
                .into_any_element()
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .gap(px(20.))
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn clear_history(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut details = v_flex();
        for (label, value) in [
            ("范围", "当前设备".into()),
            ("记录数", format!("{} 条", self.data.history.len())),
            ("可恢复性", "清空后不可恢复".into()),
        ] {
            details = details.child(
                h_flex()
                    .justify_between()
                    .gap(px(12.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(div().text_color(p.muted).child(label))
                    .child(value),
            );
        }
        column(
            COLUMN,
            v_flex()
                .gap(px(16.))
                .child(heading("清空历史确认", "", p))
                .child(
                    panel(p)
                        .p(px(18.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(self.section("清空这台设备的浏览记录？", p))
                        .child(
                            div()
                                .text_color(p.muted)
                                .child("将移除全部浏览历史。保留已收藏的词条和笔记。"),
                        )
                        .child(details)
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(Button::new("keep-history").label("保留记录").on_click(
                                    cx.listener(|this, _, _, cx| this.navigate(Page::History, cx)),
                                ))
                                .child(
                                    Button::new("confirm-clear-history")
                                        .label("确认清空")
                                        .primary()
                                        .disabled(self.busy)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.request::<serde_json::Value>(
                                                Request::ClearHistory,
                                                window,
                                                cx,
                                                |this, _, window, cx| {
                                                    this.navigate(Page::History, cx);
                                                    this.flash("历史已清空", window, cx);
                                                },
                                            );
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
    }

    fn section(&self, title: &'static str, p: Palette) -> Div {
        div()
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.ink)
            .child(title)
    }

    fn library(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut sources = v_flex();
        for (index, source) in self.data.sources.iter().enumerate() {
            let remote = source.starts_with("http");
            let name = url::Url::parse(source)
                .ok()
                .and_then(|url| {
                    if remote {
                        url.host_str().map(str::to_owned)
                    } else {
                        url.to_file_path()
                            .ok()?
                            .file_stem()?
                            .to_str()
                            .map(str::to_owned)
                    }
                })
                .unwrap_or_else(|| {
                    if remote {
                        "Dictionary server"
                    } else {
                        "Local dictionary"
                    }
                    .into()
                });
            let label = name.clone();
            sources = sources.child(
                h_flex()
                    .px(px(20.))
                    .py(px(14.))
                    .gap(px(14.))
                    .border_t_1()
                    .border_color(p.line)
                    .child(
                        div()
                            .size(px(36.))
                            .rounded(px(9.))
                            .bg(p.tint)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                icon(
                                    if remote {
                                        IconName::Globe
                                    } else {
                                        IconName::BookOpen
                                    },
                                    18.,
                                )
                                .text_color(p.accent),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(source.clone()),
                            ),
                    )
                    .child(
                        Button::new(("remove", index))
                            .small()
                            .ghost()
                            .label("Remove")
                            .text_color(cx.theme().danger)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_source(index, label.clone(), window, cx)
                            })),
                    ),
            );
        }
        let mut modes = h_flex().gap_1().p(px(3.)).rounded(px(10.)).bg(p.soft);
        for (label, appearance) in [("System", "system"), ("Light", "light"), ("Dark", "dark")] {
            let selected = self.data.appearance == appearance;
            modes = modes.child(
                Button::new(appearance)
                    .small()
                    .w(px(76.))
                    .label(label)
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .color(if selected { p.paper } else { p.soft })
                            .foreground(if selected { p.ink } else { p.muted })
                            .hover(if selected { p.paper } else { p.tint })
                            .active(p.paper),
                    )
                    .selected(selected)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.request::<serde_json::Value>(
                            Request::Appearance {
                                appearance: appearance.into(),
                            },
                            window,
                            cx,
                            |_, _, _, _| {},
                        )
                    })),
            );
        }
        let list = panel(p)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                h_flex()
                    .px(px(20.))
                    .py(px(14.))
                    .justify_between()
                    .child(self.section("Sources", p))
                    .when(!self.data.sources.is_empty(), |row| {
                        row.child(
                            Button::new("refresh-library")
                                .small()
                                .ghost()
                                .icon(IconName::RefreshCw)
                                .label("Refresh")
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.request::<Snapshot>(
                                        Request::Snapshot,
                                        window,
                                        cx,
                                        |this, _, window, cx| {
                                            this.flash("Library refreshed", window, cx)
                                        },
                                    )
                                })),
                        )
                    }),
            )
            .when(self.data.sources.is_empty(), |panel| {
                panel.child(
                    div()
                        .px(px(20.))
                        .pb(px(18.))
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child("Dictionaries you import or connect appear here."),
                )
            })
            .children(self.data.errors.iter().map(|e| {
                div()
                    .mx(px(20.))
                    .mb(px(12.))
                    .p(px(10.))
                    .rounded(px(8.))
                    .bg(cx.theme().danger.opacity(0.08))
                    .text_size(px(12.))
                    .text_color(cx.theme().danger)
                    .child(e.clone())
            }))
            .child(sources);
        let appearance = panel(p)
            .px(px(22.))
            .py(px(16.))
            .flex()
            .items_center()
            .justify_between()
            .child(self.section("Appearance", p))
            .child(modes);
        v_flex()
            .flex_1()
            .min_h_0()
            .gap(px(20.))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_2()
                    .child(heading(
                        "词库",
                        plural(
                            self.data.dictionaries.len(),
                            "dictionary ready to use",
                            "dictionaries ready to use",
                        ),
                        p,
                    ))
                    .child(
                        Button::new("library-add")
                            .primary()
                            .icon(IconName::Plus)
                            .label("添加词典")
                            .disabled(self.busy)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.navigate(Page::AddSource, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("library-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .gap(px(16.))
                            .pb(px(24.))
                            .when(!self.data.dictionaries.is_empty(), |page| {
                                page.child(self.library_dictionaries(cx))
                            })
                            .child(list)
                            .child(appearance),
                    ),
            )
            .into_any_element()
    }

    fn preview_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let live = self.live_preview.is_some();
        let local = self.preview_local_file;
        let selected = !self.selected.is_empty();
        let has_word = !self.preview_word.read(cx).value().trim().is_empty();
        let dictionary_controls = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_color(p.muted)
                    .child(self.dictionary_name(&self.selected)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .max_w(px(320.))
                    .flex_1()
                    .child(Input::new(&self.preview_word)),
            )
            .child(
                Button::new("refresh-dictionary-preview")
                    .label("刷新")
                    .primary()
                    .disabled(self.busy || !selected || !has_word)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.preview_lookup(false, window, cx)),
                    ),
            );
        v_flex()
            .flex_1()
            .min_h_0()
            .gap(px(16.))
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(heading(
                        if local {
                            "本地 HTML 预览"
                        } else {
                            "词典实时预览"
                        },
                        "",
                        p,
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .when(!local, |row| {
                                row.child(
                                    Button::new("preview-diagnostics")
                                        .label("资源诊断")
                                        .disabled(self.busy || !selected || !has_word)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.preview_lookup(true, window, cx)
                                        })),
                                )
                            })
                            .child(
                                Button::new("preview-source")
                                    .label(if local { "预览词条" } else { "本地 HTML" })
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_preview_source(window, cx)
                                    })),
                            ),
                    ),
            )
            .when(!local, |page| page.child(dictionary_controls))
            .when(local, |page| {
                page.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().child(Input::new(&self.preview_path)))
                        .child(Button::new("preview-open").label("Browse…").on_click(
                            cx.listener(|this, _, window, cx| this.pick_file(true, window, cx)),
                        ))
                        .child(
                            Button::new("preview-refresh")
                                .label("Refresh")
                                .icon(IconName::RefreshCw)
                                .primary()
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.preview(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("preview-live")
                                .label(if live { "Live · On" } else { "Live preview" })
                                .selected(live)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.live_preview.take().is_none() {
                                        this.live_preview =
                                            Some(cx.spawn_in(window, async move |this, cx| {
                                                loop {
                                                    cx.background_executor()
                                                        .timer(Duration::from_millis(1200))
                                                        .await;
                                                    if this
                                                        .update_in(cx, |this, window, cx| {
                                                            this.preview(window, cx)
                                                        })
                                                        .is_err()
                                                    {
                                                        break;
                                                    }
                                                }
                                            }));
                                    }
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                panel(p)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .p(px(4.))
                    .when(self.preview.is_some(), |paper| {
                        paper.child(self.html_area())
                    })
                    .when(self.preview.is_none(), |paper| {
                        paper.child(self.empty_state(
                            IconName::SquareTerminal,
                            if local {
                                "尚未打开文件"
                            } else {
                                "尚未预览词条"
                            },
                            if local {
                                "打开 HTML 文件或包含 index.html 的目录。"
                            } else if selected {
                                "输入词条并刷新预览。"
                            } else {
                                "先在词库添加一部词典。"
                            },
                            None,
                            cx,
                        ))
                    }),
            )
            .into_any_element()
    }
}

impl Render for Wikit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx);
        // A text field keeps focus after its page stops drawing it; key actions
        // would then never reach this view and shortcuts would stop working.
        let fields = [
            (
                self.page == Page::Search && !self.data.dictionaries.is_empty(),
                self.search.read(cx).focus_handle(cx),
            ),
            (
                matches!(self.page, Page::ImportFile | Page::Download | Page::Connect),
                self.source.read(cx).focus_handle(cx),
            ),
            (
                self.page == Page::Preview && self.preview_local_file,
                self.preview_path.read(cx).focus_handle(cx),
            ),
            (
                self.page == Page::Preview && !self.preview_local_file,
                self.preview_word.read(cx).focus_handle(cx),
            ),
            (
                self.page == Page::Notes
                    && matches!(self.note_page, super::reading::NotePage::Legacy),
                self.notes.read(cx).focus_handle(cx),
            ),
            (
                self.page == Page::Notes
                    && matches!(self.note_page, super::reading::NotePage::Edit { .. }),
                self.note_title.read(cx).focus_handle(cx),
            ),
            (
                self.page == Page::Notes
                    && matches!(self.note_page, super::reading::NotePage::Edit { .. }),
                self.note_text.read(cx).focus_handle(cx),
            ),
        ];
        let stranded = fields
            .iter()
            .any(|(shown, handle)| !shown && handle.contains_focused(window, cx));
        if stranded || window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let showing_html = (self.page == Page::Search
            && self
                .definition
                .as_ref()
                .is_some_and(|d| d.count > 0 && d.candidates.is_empty()))
            || (self.page == Page::Preview && self.preview.is_some());
        self.browser.visible(showing_html);
        let body = match self.page {
            Page::Search => self.search_content(window, cx),
            Page::Favorites => self.collection(true, cx),
            Page::History => self.collection(false, cx),
            Page::ClearHistory => self.clear_history(cx),
            Page::Notes => self.notes_page(cx),
            Page::Library => self.library(cx),
            Page::DictionaryDetails => self.dictionary_details_page(cx),
            Page::AddSource | Page::ImportFile | Page::Download | Page::Connect => {
                self.source_page(cx)
            }
            Page::ImportProgress | Page::ImportSuccess | Page::ImportError => self.import_flow(cx),
            Page::Preview => self.preview_page(cx),
            Page::Settings | Page::Appearance | Page::About | Page::Shortcuts => {
                self.settings_page(cx)
            }
            Page::ReadingPreferences => self.reading_preferences(cx),
        };
        let content = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(12.))
            .when(
                !self.error.is_empty()
                    && self.page != Page::ImportError
                    && self.failed_lookup.is_none(),
                |column| {
                    column.child(
                        h_flex()
                            .gap_2()
                            .pl(px(12.))
                            .pr(px(4.))
                            .py(px(4.))
                            .rounded(px(10.))
                            .bg(cx.theme().danger.opacity(0.08))
                            .text_color(cx.theme().danger)
                            .text_size(px(12.))
                            .child(icon(IconName::CircleAlert, 16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(self.error.clone()),
                            )
                            .child(
                                Button::new("dismiss-error")
                                    .ghost()
                                    .small()
                                    .icon(IconName::Close)
                                    .accessibility_label("Dismiss error")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.error.clear();
                                        cx.notify();
                                    })),
                            ),
                    )
                },
            )
            .child(body);
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(p.canvas)
            .text_color(p.ink)
            .text_size(px(13.))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.browser.focus_ui_on_pointer()))
            .on_action(
                cx.listener(|this, _: &FocusSearch, window, cx| this.focus_search(window, cx)),
            )
            .on_action(cx.listener(|this, _: &SaveNotes, window, cx| {
                if this.page == Page::Notes {
                    this.save_notes(window, cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &PreviousWord, window, cx| this.browse(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &NextWord, window, cx| this.browse(1, window, cx)))
            .on_action(cx.listener(|this, _: &ClearSearch, window, cx| {
                if this.page == Page::Search {
                    this.close_reading(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SearchPage, _, cx| this.navigate(Page::Search, cx)))
            .on_action(
                cx.listener(|this, _: &FavoritesPage, _, cx| this.navigate(Page::Favorites, cx)),
            )
            .on_action(cx.listener(|this, _: &HistoryPage, _, cx| this.navigate(Page::History, cx)))
            .on_action(cx.listener(|this, _: &NotesPage, _, cx| this.navigate(Page::Notes, cx)))
            .on_action(cx.listener(|this, _: &LibraryPage, _, cx| this.navigate(Page::Library, cx)))
            .on_action(cx.listener(|this, _: &PreviewPage, _, cx| this.navigate(Page::Preview, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    this.source.update(cx, |input, cx| {
                        input.set_value(path.to_string_lossy().to_string(), window, cx)
                    });
                    this.import_paths = paths.paths().to_vec();
                    this.navigate(Page::ImportFile, cx);
                }
            }))
            .child(self.titlebar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.sidebar(window.viewport_size().width < px(880.), cx))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .px(px(20.))
                            .pt(px(16.))
                            .pb(px(16.))
                            .child(column(
                                if self.page == Page::Search {
                                    920.
                                } else {
                                    COLUMN
                                },
                                content,
                            ))
                            .when(!self.message.is_empty(), |column| {
                                column.child(
                                    h_flex()
                                        .absolute()
                                        .bottom(px(22.))
                                        .left_0()
                                        .right_0()
                                        .justify_center()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .px(px(14.))
                                                .py(px(8.))
                                                .rounded(px(18.))
                                                .bg(p.ink)
                                                .text_color(p.canvas)
                                                .text_size(px(12.))
                                                .shadow_md()
                                                .child(icon(IconName::Check, 13.))
                                                .child(self.message.clone()),
                                        ),
                                )
                            }),
                    ),
            )
    }
}
