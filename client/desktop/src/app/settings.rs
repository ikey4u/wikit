use super::*;
use crate::design::{Palette, heading, panel};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable, Selectable, h_flex, v_flex};

impl Wikit {
    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx);
        match self.page {
            Page::Appearance => self.appearance_page(p, cx),
            Page::About => self.about_page(p, cx),
            Page::Shortcuts => self.shortcuts_page(p, cx),
            _ => {
                let mut page = v_flex().gap(px(10.)).child(heading("设置总览", "", p));
                for (title, summary, destination) in [
                    ("外观与主题", "跟随系统、浅色、深色", Page::Appearance),
                    ("阅读偏好", "字号、行距与词典样式", Page::ReadingPreferences),
                    ("服务器连接", "管理远程词典来源", Page::Library),
                    ("键盘快捷键", "查看查词和笔记操作的按键", Page::Shortcuts),
                    ("关于 Wikit", "版本、协议与项目说明", Page::About),
                ] {
                    page = page.child(
                        panel(p).p(px(14.)).child(
                            h_flex()
                                .gap(px(16.))
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap(px(4.))
                                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(p.muted)
                                                .child(summary),
                                        ),
                                )
                                .child(
                                    Button::new(title)
                                        .ghost()
                                        .label("打开 →")
                                        .accessibility_label(title)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.navigate(destination, cx)
                                        })),
                                ),
                        ),
                    );
                }
                page.into_any_element()
            }
        }
    }

    fn appearance_page(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut modes = h_flex().gap(px(8.));
        for (label, mode) in [("跟随系统", "system"), ("浅色", "light"), ("深色", "dark")] {
            modes = modes.child(
                Button::new(mode)
                    .label(label)
                    .selected(self.data.appearance == mode)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.request::<serde_json::Value>(
                            Request::Appearance {
                                appearance: mode.into(),
                            },
                            window,
                            cx,
                            |_, _, _, _| {},
                        );
                    })),
            );
        }
        let has_entry = self
            .definition
            .as_ref()
            .is_some_and(|definition| definition.count > 0);
        v_flex()
            .gap(px(14.))
            .child(heading("外观", "", p))
            .child(div().child("显示模式"))
            .child(modes)
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("night-entry")
                            .label("预览夜间词条")
                            .disabled(self.busy || (!has_entry && self.data.history.is_empty()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.request::<serde_json::Value>(
                                    Request::Appearance {
                                        appearance: "dark".into(),
                                    },
                                    window,
                                    cx,
                                    move |this, _, window, cx| {
                                        if !has_entry
                                            && let Some(recent) = this.data.history.first().cloned()
                                        {
                                            this.lookup(Some(recent), window, cx);
                                        } else {
                                            this.navigate(Page::Search, cx);
                                        }
                                    },
                                );
                            })),
                    )
                    .child(self.return_to_settings(cx)),
            )
            .into_any_element()
    }

    fn about_page(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let platform = match std::env::consts::OS {
            "macos" => "macOS",
            "windows" => "Windows",
            _ => "Linux",
        };
        let mut details = v_flex();
        for (label, value) in [
            ("版本", env!("CARGO_PKG_VERSION")),
            ("平台", platform),
            ("词典格式", "Wikit、MDX、StarDict、DICT、XDXF"),
            ("数据位置", "当前设备本地"),
            ("开源协议", "MIT"),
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
        v_flex()
            .gap(px(14.))
            .child(heading("关于与版本", "本地优先的词典工具", p))
            .child(panel(p).p(px(16.)).child(details))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("project-home")
                            .ghost()
                            .label("项目主页")
                            .on_click(|_, _, cx| cx.open_url("https://github.com/ikey4u/wikit")),
                    )
                    .child(self.return_to_settings(cx)),
            )
            .into_any_element()
    }

    fn shortcuts_page(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let primary = if cfg!(target_os = "macos") {
            "⌘ "
        } else {
            "Ctrl + "
        };
        let mut bindings = v_flex().gap(px(6.));
        for (title, description, keys) in [
            ("查找单词", "聚焦搜索输入", format!("{primary}F")),
            ("保存笔记", "保存正在编辑的笔记", format!("{primary}S")),
            ("返回", "查看上一个查询结果", "Alt + ←".to_string()),
            ("前进", "查看下一个查询结果", "Alt + →".to_string()),
            ("关闭词条", "退出当前查词结果", "Esc".to_string()),
        ] {
            bindings = bindings.child(
                panel(p).p(px(14.)).child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(
                            v_flex()
                                .gap(px(4.))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                                .child(
                                    div()
                                        .text_color(p.muted)
                                        .text_size(px(12.))
                                        .child(description),
                                ),
                        )
                        .child(
                            div()
                                .bg(p.soft)
                                .rounded(px(5.))
                                .px(px(8.))
                                .py(px(4.))
                                .child(keys),
                        ),
                ),
            );
        }
        v_flex()
            .gap(px(14.))
            .child(heading("键盘快捷键", "", p))
            .child(bindings)
            .child(h_flex().child(self.return_to_settings(cx)))
            .into_any_element()
    }

    fn return_to_settings(&self, cx: &mut Context<Self>) -> Button {
        Button::new("return-to-settings")
            .ghost()
            .label("返回设置")
            .on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Settings, cx)))
    }
}
