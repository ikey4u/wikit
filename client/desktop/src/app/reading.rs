use super::*;
use crate::design::{Palette, heading, panel};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::{Disableable, Selectable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use wikit_client::WordNote;

pub(super) enum NotePage {
    Directory,
    Detail(u32),
    Edit {
        id: Option<u32>,
        entry: Option<Bookmark>,
        from_search: bool,
    },
    Legacy,
}

impl Wikit {
    pub(super) fn open_word_note(
        &mut self,
        id: Option<u32>,
        link_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .definition
            .as_ref()
            .filter(|definition| link_current && definition.count > 0)
            .map(|definition| Bookmark {
                dictionary: definition.dictionary.clone(),
                word: definition.word.clone(),
            });
        let existing = self.data.word_notes.iter().find(|note| match id {
            Some(id) => note.id == id,
            None => current.is_some() && note.entry == current,
        });
        let title = existing
            .map(|note| note.title.clone())
            .or_else(|| current.as_ref().map(|entry| entry.word.clone()))
            .unwrap_or_default();
        let text = existing.map(|note| note.text.clone()).unwrap_or_default();
        let entry = existing.and_then(|note| note.entry.clone()).or(current);
        let id = existing.map(|note| note.id);
        let from_search = self.page == Page::Search;
        self.navigate(Page::Notes, cx);
        self.note_title
            .update(cx, |input, cx| input.set_value(title, window, cx));
        self.note_text
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.note_page = NotePage::Edit {
            id,
            entry,
            from_search,
        };
        cx.notify();
    }

    pub(super) fn save_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.note_page {
            NotePage::Legacy => {
                let notes = self.notes.read(cx).value().to_string();
                self.request::<serde_json::Value>(
                    Request::SaveNotes { notes },
                    window,
                    cx,
                    |this, _, window, cx| this.flash("笔记已保存", window, cx),
                );
            }
            NotePage::Edit { id, entry, .. } => {
                let title = self.note_title.read(cx).value().to_string();
                let text = self.note_text.read(cx).value().to_string();
                if title.trim().is_empty() || text.trim().is_empty() {
                    return;
                }
                self.request::<WordNote>(
                    Request::SaveWordNote {
                        id: *id,
                        title,
                        text,
                        entry: entry.clone(),
                    },
                    window,
                    cx,
                    |this, note, _, _| this.note_page = NotePage::Detail(note.id),
                );
            }
            _ => {}
        }
    }

    pub(super) fn notes_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let page = match &self.note_page {
            NotePage::Directory => {
                let mut rows = v_flex().gap(px(3.));
                for note in &self.data.word_notes {
                    let id = note.id;
                    rows = rows.child(
                        Button::new(("word-note", id as usize))
                            .ghost()
                            .w_full()
                            .h(px(57.))
                            .child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap(px(4.))
                                    .child(div().truncate().child(note.title.clone()))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(p.muted)
                                            .child(
                                                note.text
                                                    .lines()
                                                    .next()
                                                    .unwrap_or_default()
                                                    .to_owned(),
                                            ),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.note_page = NotePage::Detail(id);
                                cx.notify();
                            })),
                    );
                }
                if !self.data.notes.is_empty() {
                    rows = rows.child(
                        Button::new("legacy-notes")
                            .ghost()
                            .label("旧版笔记")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.note_page = NotePage::Legacy;
                                cx.notify();
                            })),
                    );
                }
                v_flex()
                    .gap(px(16.))
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(heading("笔记", "", p))
                            .child(
                                Button::new("create-word-note")
                                    .primary()
                                    .label("＋ 新建")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_word_note(None, true, window, cx)
                                    })),
                            ),
                    )
                    .when(
                        self.data.word_notes.is_empty() && self.data.notes.is_empty(),
                        |body| body.child(div().text_color(p.muted).child("暂无笔记")),
                    )
                    .child(
                        div()
                            .id("word-notes-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(rows),
                    )
            }
            NotePage::Detail(id) => {
                let note = self.data.word_notes.iter().find(|note| note.id == *id);
                let mut detail = v_flex().gap(px(16.)).child(heading("词条笔记", "", p));
                if let Some(note) = note {
                    let id = note.id;
                    detail = detail
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(21.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(note.title.clone()),
                                )
                                .child(Button::new("edit-word-note").label("编辑").on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        this.open_word_note(Some(id), false, window, cx)
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .id("word-note-body")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(note.text.clone()),
                        );
                    if let Some(entry) = note.entry.clone() {
                        let available = self
                            .data
                            .dictionaries
                            .iter()
                            .any(|book| book.id == entry.dictionary);
                        detail = detail.child(
                            Button::new("open-note-entry")
                                .label(if available {
                                    "打开词条"
                                } else {
                                    "词典来源暂不可用"
                                })
                                .disabled(!available || self.busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.lookup(Some(entry.clone()), window, cx);
                                })),
                        );
                    }
                }
                detail.child(self.close_note_button(cx))
            }
            NotePage::Edit {
                id, from_search, ..
            } => {
                let id = *id;
                let from_search = *from_search;
                v_flex()
                    .gap(px(12.))
                    .child(heading("编辑笔记", "", p))
                    .child(div().child("标题"))
                    .child(Input::new(&self.note_title))
                    .child(div().child("笔记"))
                    .child(
                        panel(p)
                            .h(px(172.))
                            .p(px(8.))
                            .child(Textarea::new(&self.note_text).bordered(false).h_full()),
                    )
                    .child(
                        h_flex()
                            .gap(px(10.))
                            .child(Button::new("cancel-word-note").label("取消").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if from_search {
                                        this.navigate(Page::Search, cx);
                                    } else {
                                        this.note_page =
                                            id.map_or(NotePage::Directory, NotePage::Detail);
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(
                                Button::new("save-word-note")
                                    .primary()
                                    .label("保存笔记")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_notes(window, cx)
                                    })),
                            ),
                    )
            }
            NotePage::Legacy => v_flex()
                .gap(px(12.))
                .child(heading("旧版笔记", "", p))
                .child(
                    panel(p)
                        .flex_1()
                        .min_h_0()
                        .p(px(8.))
                        .child(Textarea::new(&self.notes).bordered(false).h_full()),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .child(self.close_note_button(cx))
                        .child(
                            Button::new("save-legacy-notes")
                                .primary()
                                .label("保存笔记")
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.save_notes(window, cx)),
                                ),
                        ),
                ),
        };
        page.flex_1().min_h_0().into_any_element()
    }

    fn close_note_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("close-note")
            .ghost()
            .label("返回笔记")
            .on_click(cx.listener(|this, _, _, cx| {
                this.note_page = NotePage::Directory;
                cx.notify();
            }))
    }

    pub(super) fn reading_preferences(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let draft = &self.reading_draft;
        let font = self.reading_options(
            "正文字号",
            &[
                (17, "标准 · 17px"),
                (19, "较大 · 19px"),
                (22, "最大 · 22px"),
            ],
            true,
            cx,
        );
        let spacing = self.reading_options(
            "行间距",
            &[(18, "舒适 · 1.8"), (15, "紧凑 · 1.5"), (20, "宽松 · 2.0")],
            false,
            cx,
        );
        let preserve = draft.preserve_dictionary_style;
        let bilingual = draft.bilingual_examples;
        v_flex()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .child(heading("阅读偏好", "", p))
            .child(font)
            .child(spacing)
            .child(
                Button::new("preserve-dictionary-style")
                    .label(if preserve {
                        "✓ 保留词典原始样式"
                    } else {
                        "保留词典原始样式"
                    })
                    .selected(preserve)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reading_draft.preserve_dictionary_style =
                            !this.reading_draft.preserve_dictionary_style;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("bilingual-examples")
                    .label(if bilingual {
                        "✓ 显示双语例句"
                    } else {
                        "显示双语例句"
                    })
                    .selected(bilingual)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reading_draft.bilingual_examples =
                            !this.reading_draft.bilingual_examples;
                        cx.notify();
                    })),
            )
            .child(
                panel(p)
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(p.muted)
                            .text_size(px(12.))
                            .child("阅读效果预览"),
                    )
                    .child(div().text_size(px(27.)).child("serendipity"))
                    .child(
                        div()
                            .text_size(px(f32::from(draft.font_size)))
                            .line_height(px(f32::from(draft.font_size)
                                * f32::from(draft.line_spacing)
                                / 10.))
                            .child("不期而遇的美好。\n每一个词，都是通向世界的一扇窗。"),
                    ),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(
                        Button::new("cancel-reading").label("取消").on_click(
                            cx.listener(|this, _, _, cx| this.navigate(Page::Settings, cx)),
                        ),
                    )
                    .child(
                        Button::new("save-reading")
                            .primary()
                            .label("保存阅读偏好")
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.request::<serde_json::Value>(
                                    Request::SaveReadingPreferences {
                                        preferences: this.reading_draft.clone(),
                                    },
                                    window,
                                    cx,
                                    |this, _, _, cx| this.navigate(Page::Settings, cx),
                                );
                            })),
                    ),
            )
            .into_any_element()
    }

    fn reading_options(
        &self,
        label: &'static str,
        choices: &[(u8, &'static str)],
        font: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let selected = if font {
            self.reading_draft.font_size
        } else {
            self.reading_draft.line_spacing
        };
        let mut row = h_flex().gap(px(8.)).items_center().child(label);
        for &(choice, title) in choices {
            row = row.child(
                Button::new(title)
                    .small()
                    .label(title)
                    .selected(selected == choice)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if font {
                            this.reading_draft.font_size = choice;
                        } else {
                            this.reading_draft.line_spacing = choice;
                        }
                        cx.notify();
                    })),
            );
        }
        row
    }
}
