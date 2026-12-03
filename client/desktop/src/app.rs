mod dictionary_details;
mod reading;
mod settings;
mod ui;

use crate::browser::Browser;
use futures::StreamExt;
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{
    ActiveTheme, Theme, ThemeMode,
    input::{InputEvent, InputState, TextareaState},
};
use gpui_kit::*;
use serde::de::DeserializeOwned;
use std::{path::PathBuf, rc::Rc, time::Duration};
use wikit_client::{
    Bookmark, Client, Definition, DictionaryDetails, HtmlPage, ImportPhase, ImportProgress,
    ImportStatistics, ImportStatus, ReadingPreferences, Request, Snapshot,
};

actions!(
    wikit,
    [
        FocusSearch,
        SaveNotes,
        PreviousWord,
        NextWord,
        SearchPage,
        FavoritesPage,
        HistoryPage,
        NotesPage,
        LibraryPage,
        PreviewPage,
        ClearSearch
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Search,
    Favorites,
    History,
    ClearHistory,
    Notes,
    Library,
    DictionaryDetails,
    AddSource,
    ImportFile,
    Download,
    Connect,
    ImportProgress,
    ImportSuccess,
    ImportError,
    Preview,
    Settings,
    Appearance,
    About,
    ReadingPreferences,
    Shortcuts,
}
impl Page {
    const ALL: [Self; 6] = [
        Self::Search,
        Self::Favorites,
        Self::History,
        Self::Notes,
        Self::Library,
        Self::Preview,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Search => "查词",
            Self::Favorites => "收藏",
            Self::History | Self::ClearHistory => "历史",
            Self::Notes => "笔记",
            Self::Library => "词库",
            Self::DictionaryDetails => "词典详情",
            Self::AddSource => "添加词典",
            Self::ImportFile => "导入本地词典",
            Self::Download => "下载到本机",
            Self::Connect => "连接在线词典",
            Self::ImportProgress => "导入与索引进度",
            Self::ImportSuccess => "导入完成",
            Self::ImportError => "导入失败",
            Self::Preview => "预览",
            Self::Settings => "设置",
            Self::Appearance => "外观",
            Self::About => "关于与版本",
            Self::ReadingPreferences => "阅读偏好",
            Self::Shortcuts => "键盘快捷键",
        }
    }
}

pub fn bind_keys(cx: &mut App) {
    macro_rules! primary {
        ($key:literal) => {
            if cfg!(target_os = "macos") {
                concat!("cmd-", $key)
            } else {
                concat!("ctrl-", $key)
            }
        };
    }
    cx.bind_keys([
        KeyBinding::new(primary!("f"), FocusSearch, None),
        KeyBinding::new(primary!("s"), SaveNotes, None),
        KeyBinding::new("alt-left", PreviousWord, None),
        KeyBinding::new("alt-right", NextWord, None),
        KeyBinding::new(primary!("1"), SearchPage, None),
        KeyBinding::new(primary!("2"), FavoritesPage, None),
        KeyBinding::new(primary!("3"), HistoryPage, None),
        KeyBinding::new(primary!("4"), NotesPage, None),
        KeyBinding::new(primary!("5"), LibraryPage, None),
        KeyBinding::new(primary!("6"), PreviewPage, None),
        KeyBinding::new("escape", ClearSearch, None),
    ]);
}

enum BrowserEvent {
    Loaded(zebkit::LoadEvent, String),
    Key(String),
}

#[derive(Clone)]
struct DictionaryChoice {
    id: String,
    name: SharedString,
    source: SharedString,
}
impl SelectItem for DictionaryChoice {
    type Value = String;
    fn value(&self) -> &String {
        &self.id
    }
    fn title(&self) -> SharedString {
        format!("{} · {}", self.name, self.source).into()
    }
    fn display_title(&self) -> Option<AnyElement> {
        Some(div().truncate().child(self.name.clone()).into_any_element())
    }
    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        gpui_kit::component::h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(div().flex_1().truncate().child(self.name.clone()))
            .child(
                div()
                    .max_w(px(180.))
                    .truncate()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(self.source.clone()),
            )
    }
}

pub struct Wikit {
    client: Client,
    data: Snapshot,
    page: Page,
    search: Entity<InputState>,
    dictionary_picker: Entity<SelectState<SearchableVec<DictionaryChoice>>>,
    source: Entity<InputState>,
    preview_path: Entity<InputState>,
    preview_word: Entity<InputState>,
    preview_local_file: bool,
    notes: Entity<TextareaState>,
    notes_ready: bool,
    note_page: reading::NotePage,
    note_title: Entity<InputState>,
    note_text: Entity<TextareaState>,
    reading_draft: ReadingPreferences,
    selected: String,
    import_retry_page: Page,
    import_paths: Vec<PathBuf>,
    imported_dictionary: Option<String>,
    import_progress: Option<ImportProgress>,
    import_statistics: Option<ImportStatistics>,
    import_watch: Option<Task<()>>,
    busy: bool,
    message: String,
    error: String,
    failed_lookup: Option<(Bookmark, bool)>,
    browser: Rc<Browser>,
    definition: Option<Definition>,
    dictionary_details: Option<DictionaryDetails>,
    preview: Option<HtmlPage>,
    trail: Vec<Definition>,
    position: usize,
    sequence: u64,
    focus: FocusHandle,
    smoke: Option<PathBuf>,
    live_preview: Option<Task<()>>,
}

impl Wikit {
    pub fn new(
        directory: PathBuf,
        dictionary: Option<String>,
        word: Option<String>,
        smoke: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let dictionary_picker = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(Vec::<DictionaryChoice>::new()),
                None,
                window,
                cx,
            )
            .searchable(true)
        });
        cx.subscribe_in(&dictionary_picker, window, |this, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(id)) = event {
                this.choose_dictionary(id.clone(), window, cx);
            }
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("输入要查的词"));
        let source =
            cx.new(|cx| InputState::new(window, cx).placeholder("Download URL or file path"));
        let preview_path = cx.new(|cx| {
            InputState::new(window, cx).placeholder("HTML file or folder containing index.html")
        });
        let preview_word = cx.new(|cx| InputState::new(window, cx).placeholder("输入要预览的词"));
        let notes =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("Write an example or a note…"));
        let note_title = cx.new(|cx| InputState::new(window, cx).placeholder("标题"));
        let note_text = cx.new(|cx| TextareaState::new(window, cx).placeholder("笔记内容"));
        cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.lookup(None, window, cx),
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
        })
        .detach();
        cx.subscribe_in(&source, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.add_source(window, cx);
            }
        })
        .detach();
        cx.subscribe_in(&preview_path, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.preview(window, cx);
            }
        })
        .detach();
        cx.subscribe_in(&preview_word, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.preview_lookup(false, window, cx);
            }
        })
        .detach();
        let browser = Rc::new(Browser::new(window).expect("attach zebkit to GPUI"));
        let (events, mut received) = futures::channel::mpsc::unbounded();
        let load = events.clone();
        browser.view.on_load(move |event, url| {
            let _ = load.unbounded_send(BrowserEvent::Loaded(event, url.into()));
        });
        browser.view.on_reserved_key(move |key| {
            let _ = events.unbounded_send(BrowserEvent::Key(key.into()));
        });
        let primary = if cfg!(target_os = "macos") {
            "Meta"
        } else {
            "Ctrl"
        };
        let keys: Vec<String> = [
            "KeyF", "KeyS", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6",
        ]
        .into_iter()
        .map(|key| format!("{primary}+{key}"))
        .chain(["Alt+ArrowLeft".into(), "Alt+ArrowRight".into()])
        .collect();
        let _ = browser
            .view
            .set_reserved_keys(&serde_json::to_string(&keys).unwrap());
        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = received.next().await {
                if this
                    .update_in(cx, |this, window, cx| match event {
                        BrowserEvent::Key(key) => this.browser_key(&key, window, cx),
                        BrowserEvent::Loaded(zebkit::LoadEvent::Failed, _) => {
                            this.error =
                                "Dictionary page failed to load. Try again or check its resources."
                                    .into();
                            cx.notify();
                        }
                        BrowserEvent::Loaded(zebkit::LoadEvent::Finished, url)
                            if url.starts_with("wikit-page:") =>
                        {
                            this.capture_smoke(window, cx)
                        }
                        _ => {}
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.observe_window_appearance(window, |this, window, cx| {
            if this.data.appearance == "system" {
                Theme::sync_system_appearance(Some(window), cx);
                crate::design::apply(cx);
                this.sync_browser_scheme(cx);
                cx.notify();
            }
        })
        .detach();
        let mut app = Self {
            client: Client::new(directory),
            data: Snapshot::default(),
            page: Page::Search,
            search,
            dictionary_picker,
            source,
            preview_path,
            preview_word,
            preview_local_file: false,
            notes,
            notes_ready: false,
            note_page: reading::NotePage::Directory,
            note_title,
            note_text,
            reading_draft: ReadingPreferences::default(),
            selected: String::new(),
            import_retry_page: Page::ImportFile,
            import_paths: Vec::new(),
            imported_dictionary: None,
            import_progress: None,
            import_statistics: None,
            import_watch: None,
            busy: false,
            message: String::new(),
            error: String::new(),
            failed_lookup: None,
            browser,
            definition: None,
            dictionary_details: None,
            preview: None,
            trail: Vec::new(),
            position: 0,
            sequence: 0,
            focus: cx.focus_handle(),
            smoke,
            live_preview: None,
        };
        let request = dictionary
            .map(|source| Request::AddSource { source })
            .unwrap_or(Request::Snapshot);
        app.request::<Snapshot>(request, window, cx, move |this, _, window, cx| {
            if let Some(word) = word {
                this.search
                    .update(cx, |input, cx| input.set_value(word, window, cx));
                this.lookup(None, window, cx);
            } else {
                this.focus_search(window, cx);
            }
        });
        app
    }

    fn request<T: DeserializeOwned + Send + 'static>(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        self.failed_lookup = None;
        self.message.clear();
        let lookup = match &request {
            Request::Lookup { dictionary, word } | Request::LookupHeadword { dictionary, word } => {
                Some((
                    Bookmark {
                        dictionary: dictionary.clone(),
                        word: word.clone(),
                    },
                    matches!(&request, Request::LookupHeadword { .. }),
                ))
            }
            _ => None,
        };
        let client = self.client.clone();
        let task = cx.background_executor().spawn(async move {
            let response = client.request_for_custom_origin::<T>(request)?;
            let snapshot = client.request::<Snapshot>(Request::Snapshot)?;
            Ok::<_, String>((response, snapshot))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                this.import_watch = None;
                match result {
                    Ok((response, snapshot)) => {
                        this.apply(snapshot, window, cx);
                        done(this, response, window, cx);
                    }
                    Err(error) => {
                        this.error = error;
                        if this.page == Page::Search && lookup.is_some() {
                            this.definition = None;
                            this.failed_lookup = lookup;
                        }
                        if this.page == Page::ImportProgress {
                            this.navigate(Page::ImportError, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, snapshot: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        if !snapshot.dictionaries.iter().any(|d| d.id == self.selected) {
            self.selected = snapshot
                .dictionaries
                .iter()
                .find(|d| d.id == snapshot.selected)
                .or_else(|| snapshot.dictionaries.first())
                .map(|d| d.id.clone())
                .unwrap_or_default();
        }
        if self.definition.as_ref().is_some_and(|entry| {
            !snapshot
                .dictionaries
                .iter()
                .any(|d| d.id == entry.dictionary)
        }) {
            self.definition = None;
        }
        if !self.notes_ready {
            self.notes.update(cx, |notes, cx| {
                notes.set_value(snapshot.notes.clone(), window, cx)
            });
            self.notes_ready = true;
        }
        if self.data.appearance != snapshot.appearance {
            match snapshot.appearance.as_str() {
                "dark" => Theme::change(ThemeMode::Dark, Some(window), cx),
                "light" => Theme::change(ThemeMode::Light, Some(window), cx),
                _ => Theme::sync_system_appearance(Some(window), cx),
            }
        }
        self.dictionary_picker.update(cx, |picker, cx| {
            let items: Vec<DictionaryChoice> = snapshot
                .dictionaries
                .iter()
                .map(|d| DictionaryChoice {
                    id: d.id.clone(),
                    name: d.name.clone().into(),
                    source: d
                        .server
                        .as_ref()
                        .map(|s| format!("Online · {s}"))
                        .unwrap_or_else(|| "On device".into())
                        .into(),
                })
                .collect();
            picker.set_items(SearchableVec::new(items), window, cx);
            picker.set_selected_value(&self.selected, window, cx);
        });
        if self.data.appearance != snapshot.appearance {
            crate::design::apply(cx);
            self.sync_browser_scheme(cx);
        }
        self.data = snapshot;
    }

    fn choose_dictionary(
        &mut self,
        dictionary: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.navigate(Page::Search, cx);
        if self.selected == dictionary {
            return;
        }
        let word = (self.definition.is_some() || self.failed_lookup.is_some())
            .then(|| {
                let word = self.search.read(cx).value().trim().to_owned();
                word
            })
            .filter(|word| !word.is_empty());
        self.request::<serde_json::Value>(
            Request::Select {
                dictionary: dictionary.clone(),
            },
            window,
            cx,
            move |this, _, window, cx| {
                this.selected = dictionary.clone();
                this.definition = None;
                this.dictionary_picker.update(cx, |picker, cx| {
                    picker.set_selected_value(&dictionary, window, cx);
                });
                if let Some(word) = word {
                    this.lookup(Some(Bookmark { dictionary, word }), window, cx);
                }
            },
        );
    }

    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == page
            && (page != Page::Notes || matches!(self.note_page, reading::NotePage::Directory))
        {
            return;
        }
        self.page = page;
        self.failed_lookup = None;
        if page == Page::Notes {
            self.note_page = reading::NotePage::Directory;
        }
        if page == Page::ReadingPreferences {
            self.reading_draft = self.data.reading.clone();
        }
        if page != Page::Preview {
            self.live_preview = None;
        }
        match page {
            Page::Search => {
                if let Some(definition) = self
                    .definition
                    .clone()
                    .filter(|definition| definition.candidates.is_empty())
                {
                    self.show_html(&definition.html, &definition.base_url);
                }
            }
            Page::Preview => {
                if let Some(preview) = self.preview.clone() {
                    self.show_html(&preview.html, &preview.base_url);
                }
            }
            _ => {}
        }
        self.error.clear();
        cx.notify();
    }

    fn lookup(&mut self, bookmark: Option<Bookmark>, window: &mut Window, cx: &mut Context<Self>) {
        self.lookup_entry(bookmark, false, window, cx);
    }

    fn lookup_entry(
        &mut self,
        bookmark: Option<Bookmark>,
        exact: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let word = bookmark
            .as_ref()
            .map(|b| b.word.clone())
            .unwrap_or_else(|| self.search.read(cx).value().trim().to_owned());
        let dictionary = bookmark
            .map(|b| b.dictionary)
            .unwrap_or_else(|| self.selected.clone());
        if word.is_empty() || dictionary.is_empty() {
            return;
        }
        if self.busy {
            return;
        }
        self.navigate(Page::Search, cx);
        if self.search.read(cx).value().as_ref() != word {
            self.search
                .update(cx, |input, cx| input.set_value(word.clone(), window, cx));
        }
        let request = if exact {
            Request::LookupHeadword { dictionary, word }
        } else {
            Request::Lookup { dictionary, word }
        };
        self.request::<Definition>(request, window, cx, |this, definition, window, cx| {
            this.selected = definition.dictionary.clone();
            this.dictionary_picker.update(cx, |picker, cx| {
                picker.set_selected_value(&this.selected, window, cx)
            });
            this.search.update(cx, |input, cx| {
                input.set_value(definition.word.clone(), window, cx)
            });
            this.trail.truncate(if this.trail.is_empty() {
                0
            } else {
                this.position + 1
            });
            this.trail.push(definition.clone());
            if this.trail.len() > 50 {
                this.trail.remove(0);
            }
            this.position = this.trail.len() - 1;
            if this.page == Page::Search && definition.candidates.is_empty() {
                this.show_html(&definition.html, &definition.base_url);
            }
            this.definition = Some(definition);
        });
    }

    fn show_html(&mut self, html: &str, base: &str) {
        self.sequence += 1;
        let url = crate::pages::publish(1, self.sequence, html, base);
        self.browser.view.load_url(&url);
    }

    fn browse(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.trail.is_empty() {
            return;
        }
        self.position =
            (self.position as i32 + direction).clamp(0, self.trail.len() as i32 - 1) as usize;
        let definition = self.trail[self.position].clone();
        self.search.update(cx, |input, cx| {
            input.set_value(definition.word.clone(), window, cx)
        });
        self.selected = definition.dictionary.clone();
        self.dictionary_picker.update(cx, |picker, cx| {
            picker.set_selected_value(&self.selected, window, cx)
        });
        if definition.candidates.is_empty() {
            self.show_html(&definition.html, &definition.base_url);
        }
        self.definition = Some(definition);
        self.failed_lookup = None;
        self.page = Page::Search;
        cx.notify();
    }

    /// Show a short confirmation that clears itself, without moving the page.
    pub(crate) fn flash(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.message = text.into();
        let shown = self.message.clone();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2600))
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                if this.message == shown {
                    this.message.clear();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Leave the open definition and return to recent words, keeping the reading trail.
    pub(crate) fn close_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.definition = None;
        self.failed_lookup = None;
        self.error.clear();
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.focus_search(window, cx);
    }

    /// Ask before removing a source: its words stop resolving immediately.
    pub(crate) fn remove_source(
        &mut self,
        index: usize,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_source_removal(
            Request::RemoveSource { index },
            &format!("Remove {name}?"),
            "Its words can no longer be looked up. You can add it again at any time.",
            &["Remove", "Cancel"],
            window,
            cx,
        );
    }

    fn confirm_source_removal(
        &mut self,
        request: Request,
        title: &str,
        detail: &str,
        buttons: &[&str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(PromptLevel::Warning, title, Some(detail), buttons, cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.request::<Snapshot>(request, window, cx, |this, _, window, cx| {
                        this.definition = None;
                        this.trail.clear();
                        this.position = 0;
                        this.dictionary_details = None;
                        if this.page == Page::DictionaryDetails {
                            this.navigate(Page::Library, cx);
                        }
                        this.flash("已移除词典来源", window, cx);
                    })
                });
            }
        })
        .detach();
    }

    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Page::Search, cx);
        self.browser.focus_ui();
        self.search.update(cx, |input, cx| input.focus(window, cx));
        // Select the previous query so typing replaces it, as Find does elsewhere.
        window.defer(cx, |window, cx| {
            window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx)
        });
        cx.notify();
    }

    fn add_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.source.read(cx).value().trim().to_string();
        if self.busy
            || source.is_empty()
            || !matches!(self.page, Page::ImportFile | Page::Download | Page::Connect)
        {
            return;
        }
        let importing = self.page != Page::Connect;
        let request = if importing {
            self.imported_dictionary = None;
            self.import_statistics = None;
            self.import_progress = None;
            self.import_retry_page = self.page;
            self.navigate(Page::ImportProgress, cx);
            self.watch_import(window, cx);
            if self.import_paths.len() > 1 && self.import_paths[0].to_string_lossy() == source {
                Request::ImportFiles {
                    paths: self.import_paths.clone(),
                }
            } else {
                Request::Import { source }
            }
        } else {
            Request::AddSource { source }
        };
        self.request::<Snapshot>(request, window, cx, move |this, result, window, cx| {
            this.source
                .update(cx, |input, cx| input.set_value("", window, cx));
            this.import_paths.clear();
            if importing {
                this.imported_dictionary = result.imported_dictionary;
                this.import_statistics = result.import_statistics;
                if this.page == Page::ImportProgress {
                    this.navigate(Page::ImportSuccess, cx);
                }
            } else {
                if this.page == Page::Connect {
                    this.navigate(Page::Library, cx);
                }
                this.flash("已连接在线词典", window, cx);
            }
        });
    }

    fn watch_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.import_watch = Some(cx.spawn_in(window, async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let progress = client
                    .request::<ImportStatus>(Request::ImportProgress)
                    .ok()
                    .and_then(|status| status.progress);
                if view
                    .update_in(cx, |view, _, cx| {
                        if view.import_progress != progress {
                            view.import_progress = progress;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn pick_file(&mut self, preview: bool, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: preview,
            multiple: !preview,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                if let Some(path) = paths.first() {
                    let path = path.to_string_lossy().to_string();
                    let _ = this.update_in(cx, |this, window, cx| {
                        if preview {
                            this.preview_path
                                .update(cx, |input, cx| input.set_value(path, window, cx));
                            this.preview(window, cx);
                        } else {
                            this.source
                                .update(cx, |input, cx| input.set_value(path, window, cx));
                            this.import_paths = paths;
                            this.navigate(Page::ImportFile, cx);
                            cx.notify();
                        }
                    });
                }
            }
        })
        .detach();
    }

    fn preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.preview_path.read(cx).value().trim().to_string();
        if path.is_empty() {
            return;
        }
        self.request::<HtmlPage>(
            Request::Preview { path },
            window,
            cx,
            |this, preview, _, _| {
                if this.page == Page::Preview {
                    this.show_html(&preview.html, &preview.base_url);
                }
                this.preview = Some(preview);
            },
        );
    }

    fn preview_lookup(&mut self, diagnostics: bool, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.preview_word.read(cx).value();
        let word = input.trim();
        if word.is_empty() || self.selected.is_empty() {
            return;
        }
        self.request::<HtmlPage>(
            Request::PreviewLookup {
                dictionary: self.selected.clone(),
                word: word.into(),
                diagnostics,
            },
            window,
            cx,
            |this, preview, _, _| {
                if this.page == Page::Preview {
                    this.show_html(&preview.html, &preview.base_url);
                }
                this.preview = Some(preview);
            },
        );
    }

    fn toggle_preview_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview_local_file = !self.preview_local_file;
        self.live_preview = None;
        self.preview = None;
        self.error.clear();
        if self.preview_local_file {
            self.preview_path
                .update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.preview_word
                .update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn browser_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let value: serde_json::Value = serde_json::from_str(key).unwrap_or_default();
        let combo = value["combo"].as_str().unwrap_or_default();
        match combo.rsplit('+').next().unwrap_or_default() {
            "KeyF" => self.focus_search(window, cx),
            "KeyS" if self.page == Page::Notes => self.save_notes(window, cx),
            "ArrowLeft" => self.browse(-1, window, cx),
            "ArrowRight" => self.browse(1, window, cx),
            code => {
                if let Some(index) = code
                    .strip_prefix("Digit")
                    .and_then(|n| n.parse::<usize>().ok())
                {
                    if let Some(page) = Page::ALL.get(index.saturating_sub(1)) {
                        self.navigate(*page, cx);
                    }
                }
            }
        }
    }

    fn capture_smoke(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.smoke.take() else {
            return;
        };
        let view = self.browser.view.clone();
        cx.spawn_in(window, async move |this, cx| {
            // Native display callbacks can pause while a window is occluded.
            // Lay out the actual elements before asking Chromium for their pixels.
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            if let Err(error) = cx.update(|window, cx| window.draw(cx).clear(cx)) {
                eprintln!("Desktop smoke layout failed: {error}");
                std::process::exit(1);
            }
            cx.background_executor()
                .timer(Duration::from_millis(800))
                .await;
            let (checked, answer) = futures::channel::oneshot::channel();
            view.evaluate("window.__wikitSmoke === true", move |result| {
                let _ = checked.send(result);
            });
            match answer.await {
                Ok(Ok(result)) if result == "true" => {}
                result => {
                    eprintln!("Desktop resource assertions failed: {result:?}");
                    std::process::exit(1);
                }
            }
            let (send, result) = futures::channel::oneshot::channel();
            view.capture(move |png| {
                let _ = send.send(png.map(<[u8]>::to_vec));
            });
            let result = result
                .await
                .map_err(|e| e.to_string())
                .and_then(|png| png.map_err(|e| e.to_string()))
                .and_then(|png| {
                    let image = zebkit::services::decode_image(&png).map_err(|e| e.to_string())?;
                    let colors: std::collections::HashSet<_> = image.rgba.chunks(4).collect();
                    if image.width < 200 || image.height < 200 || colors.len() < 16 {
                        return Err("Dictionary rendered a blank or undersized page".to_string());
                    }
                    std::fs::write(&path, png).map_err(|e| e.to_string())
                });
            if let Err(error) = result {
                eprintln!("Desktop smoke test failed: {error}");
                std::process::exit(1);
            }
            println!("Desktop smoke test passed: {}", path.display());
            let _ = this.update(cx, |_, cx| cx.quit());
        })
        .detach();
    }

    pub fn close(&mut self) {
        self.browser.view.close();
        crate::pages::forget(1);
    }

    fn sync_browser_scheme(&self, cx: &App) {
        let scheme = if cx.theme().mode.is_dark() {
            "dark"
        } else {
            "light"
        };
        let _ = self
            .browser
            .view
            .set_settings(&serde_json::json!({"colorScheme": scheme}).to_string());
    }

    fn dictionary_name(&self, id: &str) -> String {
        self.data
            .dictionaries
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "Dictionary unavailable".into())
    }
}
