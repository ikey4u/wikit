use super::*;
use crate::design::{Palette, heading, panel};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable, IconName, h_flex, input::Input, v_flex};
use gpui_kit::prelude::*;

impl Wikit {
    pub(super) fn library_dictionaries(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::get(cx);
        let mut books = v_flex().gap(px(6.));
        for (online, title) in [(false, "本地词典"), (true, "在线词典")] {
            let mut matches = self
                .data
                .dictionaries
                .iter()
                .filter(|book| book.server.is_some() == online)
                .peekable();
            if matches.peek().is_none() {
                continue;
            }
            books = books.child(div().font_weight(FontWeight::SEMIBOLD).child(title));
            for book in matches {
                let id = book.id.clone();
                books = books.child(
                    panel(p).p(px(10.)).child(
                        h_flex()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(book.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(p.muted)
                                            .text_ellipsis()
                                            .child(
                                                book.server
                                                    .clone()
                                                    .unwrap_or_else(|| "本机文件".into()),
                                            ),
                                    ),
                            )
                            .child(
                                Button::new(SharedString::from(format!("details-{id}")))
                                    .ghost()
                                    .label("查看详情")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_dictionary_details(id.clone(), window, cx);
                                    })),
                            ),
                    ),
                );
            }
        }
        books
    }

    fn open_dictionary_details(
        &mut self,
        dictionary: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request::<DictionaryDetails>(
            Request::DictionaryDetails { dictionary },
            window,
            cx,
            |this, details, _, cx| {
                this.dictionary_details = Some(details);
                this.navigate(Page::DictionaryDetails, cx);
            },
        );
    }

    pub(super) fn source_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut body = v_flex()
            .gap(px(14.))
            .child(heading(self.page.label(), "", p));
        if self.page == Page::AddSource {
            for (page, symbol, title, detail, placeholder) in [
                (
                    Page::ImportFile,
                    IconName::FolderOpen,
                    "导入本地文件",
                    "选择词典主文件、MDD 和外挂音频",
                    "输入本地文件路径",
                ),
                (
                    Page::Download,
                    IconName::FileText,
                    "从网址下载",
                    "保存到设备，可离线使用",
                    "词典文件地址",
                ),
                (
                    Page::Connect,
                    IconName::Globe,
                    "连接在线词典",
                    "使用 Wikit 服务器查词",
                    "Wikit 服务地址",
                ),
            ] {
                body = body.child(
                    panel(p).p(px(12.)).child(
                        h_flex()
                            .justify_between()
                            .gap(px(12.))
                            .child(div().text_color(p.muted).child(detail))
                            .child(
                                Button::new(page.label())
                                    .icon(symbol)
                                    .label(title)
                                    .disabled(self.busy)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.error.clear();
                                        this.import_paths.clear();
                                        this.source.update(cx, |input, cx| {
                                            input.set_value("", window, cx);
                                            input.set_placeholder(placeholder, window, cx);
                                        });
                                        this.navigate(page, cx);
                                    })),
                            ),
                    ),
                );
            }
        } else {
            let (label, detail) = match self.page {
                Page::ImportFile => (
                    "开始导入",
                    "Wikit、MDX、StarDict、DICT、XDXF，可同时选择配套文件。",
                ),
                Page::Download => ("开始下载", "配套文件应与词典放在同一服务器目录。"),
                _ => ("连接服务器", "查词时从服务器读取释义与发音。"),
            };
            body = body
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&self.source).disabled(self.busy)),
                        )
                        .when(self.page == Page::ImportFile, |row| {
                            row.child(
                                Button::new("browse")
                                    .label("选择词典文件")
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick_file(false, window, cx)
                                    })),
                            )
                        })
                        .child(
                            Button::new("add-source")
                                .label(label)
                                .primary()
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_source(window, cx)),
                                ),
                        ),
                )
                .child(div().text_color(p.muted).child(detail));
            if self.page == Page::ImportFile {
                for path in &self.import_paths {
                    if let Some(name) = path.file_name() {
                        body = body.child(div().child(name.to_string_lossy().into_owned()));
                    }
                }
            }
        }
        let selecting = self.page == Page::AddSource;
        body.child(
            h_flex().child(
                Button::new("source-back")
                    .ghost()
                    .label(if selecting { "返回词库" } else { "取消" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.error.clear();
                        this.navigate(
                            if selecting {
                                Page::Library
                            } else {
                                Page::AddSource
                            },
                            cx,
                        );
                    })),
            ),
        )
        .into_any_element()
    }

    pub(super) fn import_flow(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let mut body = v_flex().gap(px(14.)).child(
            div()
                .text_size(px(12.))
                .text_color(p.muted)
                .child("选择来源  /  检查与索引  /  完成"),
        );
        match self.page {
            Page::ImportProgress => {
                let phase = self
                    .import_progress
                    .map_or(ImportPhase::CheckingFiles, |p| p.phase);
                let stage = match phase {
                    ImportPhase::CheckingFiles => "正在检查文件",
                    ImportPhase::ReadingIndex => "正在读取词典索引",
                    ImportPhase::CheckingIndex => "正在校验词典索引",
                    ImportPhase::Registering => "正在注册词典",
                };
                body = body.child(heading(stage, "导入完成后可立即查词。", p));
                if let Some(progress) = self.import_progress {
                    if let Some(total) = progress.total_words {
                        body = body.child(div().child(format!(
                            "已校验 {} / {} 个词头",
                            progress.checked_words, total
                        )));
                        if total > 0 {
                            use gpui_kit::component::progress::Progress;
                            body = body.child(
                                Progress::new("index-progress")
                                    .value(100. * progress.checked_words as f32 / total as f32),
                            );
                        }
                    }
                }
                let (file, index, register) = match phase {
                    ImportPhase::CheckingFiles => ("进行中", "等待", "等待"),
                    ImportPhase::ReadingIndex | ImportPhase::CheckingIndex => {
                        ("完成", "进行中", "等待")
                    }
                    ImportPhase::Registering => ("完成", "完成", "进行中"),
                };
                body = body.child(import_summary(
                    p,
                    [
                        ("文件检查", file),
                        ("读取与校验索引", index),
                        ("注册词典", register),
                    ],
                ));
            }
            Page::ImportSuccess => {
                let book = self
                    .imported_dictionary
                    .as_ref()
                    .and_then(|id| self.data.dictionaries.iter().find(|book| &book.id == id));
                body = body.child(heading(
                    book.map_or_else(
                        || "词典已就绪".to_string(),
                        |book| format!("{} 已就绪", book.name),
                    ),
                    "已加入本地词库。",
                    p,
                ));
                if let Some(stats) = &self.import_statistics {
                    let words = format!("{} 个", stats.indexed_words);
                    let size = format_import_size(stats.bytes);
                    let resources = format!(
                        "{} 个配套文件 · {} 个 MDD · {} 条归档音频 · {} 个外挂音频",
                        stats.companion_files,
                        stats.audio_archives,
                        stats.archived_audio,
                        stats.loose_audio,
                    );
                    let embedded = format!(
                        "CSS {} · JS {}",
                        format_import_size(stats.embedded_css_bytes as u64),
                        format_import_size(stats.embedded_js_bytes as u64),
                    );
                    body = body.child(import_summary(
                        p,
                        [
                            ("词头", words.as_str()),
                            ("资源", resources.as_str()),
                            ("内嵌资源", embedded.as_str()),
                            ("总大小", size.as_str()),
                        ],
                    ));
                }
                if let Some(book) = book {
                    let lookup = book.id.clone();
                    let details = book.id.clone();
                    body = body.child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("import-lookup")
                                    .primary()
                                    .label("开始查词")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.choose_dictionary(lookup.clone(), window, cx);
                                    })),
                            )
                            .child(Button::new("import-details").label("查看词典").on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.open_dictionary_details(details.clone(), window, cx);
                                }),
                            )),
                    );
                }
            }
            Page::ImportError => {
                body = body
                    .child(heading("无法导入词典", self.error.clone(), p))
                    .child(
                        h_flex().child(
                            Button::new("import-retry")
                                .primary()
                                .label("重新导入")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error.clear();
                                    this.navigate(this.import_retry_page, cx);
                                })),
                        ),
                    );
            }
            _ => {}
        }
        panel(p)
            .p(px(20.))
            .child(
                body.child(
                    Button::new("import-back")
                        .ghost()
                        .label("返回词库")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.page == Page::ImportError {
                                this.error.clear();
                            }
                            this.navigate(Page::Library, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    pub(super) fn dictionary_details_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        let Some(details) = &self.dictionary_details else {
            return heading("词典详情", "词典暂不可用", p).into_any_element();
        };
        let lookup_id = details.id.clone();
        let remove_id = details.id.clone();
        let online = details.server.is_some();
        let removal = if online {
            "移除服务器"
        } else {
            "移除词典"
        };
        let warning = if online {
            format!(
                "此服务器上的 {} 部词典将从词库中移除。",
                details.source_count
            )
        } else {
            "词典会从词库中移除。".into()
        };
        let mut rows = v_flex();
        for (label, value) in [
            (
                "来源",
                Some(
                    if online {
                        "在线服务器"
                    } else {
                        "本机文件"
                    }
                    .into(),
                ),
            ),
            ("服务器", details.server.clone()),
            ("词典文件", details.filename.clone()),
            ("格式", details.format.clone()),
            (
                "语言",
                Some(details.language.clone().unwrap_or_else(|| "未标注".into())),
            ),
            (
                "配套文件",
                (!details.companions.is_empty()).then(|| details.companions.join("、")),
            ),
        ] {
            if let Some(value) = value {
                rows = rows.child(
                    h_flex()
                        .justify_between()
                        .gap(px(12.))
                        .py(px(12.))
                        .border_t_1()
                        .border_color(p.line)
                        .child(div().text_color(p.muted).child(label))
                        .child(div().min_w_0().child(value)),
                );
            }
        }
        v_flex()
            .gap(px(16.))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap(px(12.))
                    .child(heading(details.name.clone(), "", p))
                    .child(
                        Button::new("dictionary-detail-lookup")
                            .primary()
                            .label("查词")
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose_dictionary(lookup_id.clone(), window, cx);
                            })),
                    ),
            )
            .child(panel(p).p(px(16.)).child(rows))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Button::new("dictionary-detail-back")
                            .label("返回词库")
                            .on_click(
                                cx.listener(|this, _, _, cx| this.navigate(Page::Library, cx)),
                            ),
                    )
                    .child(
                        Button::new("dictionary-detail-remove")
                            .ghost()
                            .label(removal)
                            .text_color(cx.theme().danger)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.confirm_source_removal(
                                    Request::RemoveDictionarySource {
                                        dictionary: remove_id.clone(),
                                    },
                                    removal,
                                    &warning,
                                    &["确认移除", "取消"],
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .into_any_element()
    }
}

fn import_summary<'a>(p: Palette, rows: impl IntoIterator<Item = (&'a str, &'a str)>) -> Div {
    v_flex().children(rows.into_iter().map(|(label, value)| {
        h_flex()
            .justify_between()
            .gap(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(p.line)
            .child(div().text_color(p.muted).child(label.to_owned()))
            .child(div().min_w_0().child(value.to_owned()))
    }))
}

fn format_import_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1048576 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.1} MiB", bytes as f64 / 1048576.),
    }
}
