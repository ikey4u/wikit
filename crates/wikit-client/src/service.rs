mod details;
mod imports;
mod reading;

pub use details::DictionaryDetails;
pub use imports::{ImportPhase, ImportProgress, ImportStatistics};
pub use reading::{ReadingPreferences, WordNote};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use url::Url;
#[cfg(test)]
use wikit_base::wikit::LocalDictionary;
use wikit_base::{audio, dictionary::Dictionary as LocalBook};

// Serializes state transactions, including commands arriving from different screens.
static TRANSACTIONS: Mutex<()> = Mutex::new(());
const MAX_HISTORY: usize = 200;
static LAST_BOOK: Mutex<Option<(PathBuf, Arc<LocalBook>)>> = Mutex::new(None);

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    sources: Vec<String>,
    titles: std::collections::BTreeMap<String, String>,
    selected: String,
    history: Vec<Bookmark>,
    favorites: Vec<Bookmark>,
    notes: String,
    word_notes: Vec<WordNote>,
    reading: ReadingPreferences,
    appearance: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub dictionary: String,
    pub word: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dictionary {
    pub id: String,
    pub name: String,
    /// Display address for a live server. Imported files are always on-device.
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Request {
    Snapshot,
    ImportProgress,
    AddSource {
        source: String,
    },
    RemoveSource {
        index: usize,
    },
    DictionaryDetails {
        dictionary: String,
    },
    RemoveDictionarySource {
        dictionary: String,
    },
    Select {
        dictionary: String,
    },
    Lookup {
        dictionary: String,
        word: String,
    },
    LookupHeadword {
        dictionary: String,
        word: String,
    },
    Favorite {
        dictionary: String,
        word: String,
    },
    ClearHistory,
    SaveNotes {
        notes: String,
    },
    SaveWordNote {
        id: Option<u32>,
        title: String,
        text: String,
        entry: Option<Bookmark>,
    },
    SaveReadingPreferences {
        preferences: ReadingPreferences,
    },
    Appearance {
        appearance: String,
    },
    Import {
        source: String,
    },
    ImportFiles {
        paths: Vec<PathBuf>,
    },
    Preview {
        path: String,
    },
    PreviewLookup {
        dictionary: String,
        word: String,
        #[serde(default)]
        diagnostics: bool,
    },
}

fn http() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

fn read_state(root: &Path) -> Result<State> {
    let file = root.join("client.json");
    if file.exists() {
        return serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Cannot read client settings: {e}"));
    }
    let mut state = State::default();
    // One-time migration; never rewrite the existing CLI/server configuration.
    if let Ok(config) = wikit_base::config::load_config() {
        state.sources = config.cltcfg.uris;
    }
    state.appearance = "system".into();
    Ok(state)
}

fn save(root: &Path, state: &State) -> Result<()> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(root.join("client.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn source_url(source: &str) -> Result<Url> {
    let source = source.trim();
    if source.is_empty() {
        return Err("Enter a dictionary path or server URL".into());
    }
    let url = if source.contains("://") {
        Url::parse(source).map_err(|e| e.to_string())?
    } else {
        Url::from_file_path(Path::new(source)).map_err(|_| "Use an absolute dictionary path")?
    };
    if !matches!(url.scheme(), "http" | "https" | "file") {
        return Err("Supported sources: file, https, http".into());
    }
    if url.scheme() != "file" && url.host_str().is_none() {
        return Err("Server URL needs a host".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("A server source must not have a query or fragment".into());
    }
    Ok(url)
}

fn endpoint(base: &Url, operation: &str, query: &[(&str, &str)]) -> Url {
    let mut url = base.clone();
    url.set_path(&format!(
        "{}/wikit/{operation}",
        base.path().trim_end_matches('/')
    ));
    url.set_query(None);
    url.set_fragment(None);
    url.query_pairs_mut().extend_pairs(query.iter().copied());
    url
}

fn get(base: &Url, operation: &str, query: &[(&str, &str)]) -> Result<reqwest::blocking::Response> {
    let mut url = endpoint(base, operation, query);
    let user = url.username().to_owned();
    let pass = url.password().map(str::to_owned);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    let mut request = http()?.get(url);
    if !user.is_empty() {
        request = request.basic_auth(user, pass);
    }
    request
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| {
            // reqwest's URL can contain query text; credentials were removed above.
            format!("Dictionary server request failed: {e}")
        })
}

fn source_id(source: &str) -> String {
    wikit_base::crypto::md5(source.as_bytes())
}
fn dictionary_id(source: &str, remote: &str) -> String {
    format!("{}:{remote}", source_id(source))
}

fn source_for<'a>(state: &'a State, dictionary: &str) -> Result<&'a str> {
    let (key, _) = dictionary
        .split_once(':')
        .ok_or("Select a dictionary first")?;
    state
        .sources
        .iter()
        .find(|s| source_id(s) == key)
        .map(String::as_str)
        .ok_or_else(|| "Dictionary was removed; select another".into())
}

fn remove_source(state: &mut State, index: usize) -> Result<()> {
    if index >= state.sources.len() {
        return Err("Source no longer exists".into());
    }
    let removed = state.sources.remove(index);
    state.titles.remove(&removed);
    let prefix = format!("{}:", source_id(&removed));
    if state.selected.starts_with(&prefix) {
        state.selected.clear();
    }
    state.history.retain(|b| !b.dictionary.starts_with(&prefix));
    state
        .favorites
        .retain(|b| !b.dictionary.starts_with(&prefix));
    Ok(())
}

fn source_dictionaries(state: &State, source: &str) -> Result<Vec<Dictionary>> {
    let url = source_url(source)?;
    if url.scheme() == "file" {
        let path = url.to_file_path().map_err(|_| "Invalid file URI")?;
        let name = match state.titles.get(source).filter(|_| path.is_file()) {
            Some(title) => title.clone(),
            None => LocalBook::open(path)
                .map_err(|e| e.to_string())?
                .name()
                .to_owned(),
        };
        return Ok(vec![Dictionary {
            id: dictionary_id(source, "local"),
            name,
            server: None,
            language: None,
        }]);
    }

    let list: Vec<wikit_proto_meta::Meta> =
        get(&url, "list", &[])?.json().map_err(|e| e.to_string())?;
    let server = url[url::Position::BeforeHost..url::Position::AfterPath]
        .trim_end_matches('/')
        .to_owned();
    Ok(list
        .into_iter()
        .map(|item| Dictionary {
            id: dictionary_id(source, &item.id),
            name: item.name,
            server: Some(server.clone()),
            language: item.language,
        })
        .collect())
}

fn catalog(state: &State) -> (Vec<Dictionary>, Vec<String>) {
    let mut dictionaries = Vec::new();
    let mut errors = Vec::new();
    for (i, source) in state.sources.iter().enumerate() {
        match source_dictionaries(state, source) {
            Ok(mut list) => dictionaries.append(&mut list),
            Err(e) => errors.push(format!("Source {}: {e}", i + 1)),
        }
    }
    (dictionaries, errors)
}

mod wikit_proto_meta {
    #[derive(serde::Deserialize)]
    pub struct Meta {
        pub id: String,
        pub name: String,
        pub language: Option<String>,
    }
}

fn snapshot(state: &State, root: &Path) -> Value {
    let (dictionaries, errors) = catalog(state);
    snapshot_with_catalog(state, root, dictionaries, errors)
}

fn imported_snapshot(state: &State, root: &Path, imported: &imports::Registration) -> Value {
    let mut response = snapshot(state, root);
    response["importedDictionary"] = json!(dictionary_id(&imported.source, "local"));
    response["importStatistics"] = json!(imported.statistics);
    response
}

fn snapshot_with_catalog(
    state: &State,
    root: &Path,
    dictionaries: Vec<Dictionary>,
    errors: Vec<String>,
) -> Value {
    let sources: Vec<String> = state
        .sources
        .iter()
        .map(|source| {
            if let Ok(mut url) = Url::parse(source) {
                let _ = url.set_username("");
                let _ = url.set_password(None);
                url.to_string()
            } else {
                source.clone()
            }
        })
        .collect();
    json!({"dictionaries": dictionaries, "errors": errors, "sources": sources, "selected": state.selected,
        "history": state.history, "favorites": state.favorites, "notes": state.notes,
        "wordNotes": state.word_notes, "reading": state.reading, "appearance": state.appearance, "dataDirectory": root.to_string_lossy()})
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn open_local(state: &State, source: &str, path: &Path) -> Result<Arc<LocalBook>> {
    if !state.titles.contains_key(source) {
        return LocalBook::open(path)
            .map(Arc::new)
            .map_err(|e| e.to_string());
    }
    let mut cached = LAST_BOOK
        .lock()
        .map_err(|_| "Dictionary cache unavailable")?;
    if let Some((_, book)) = cached.as_ref().filter(|(last, _)| last == path) {
        return Ok(Arc::clone(book));
    }
    let book = Arc::new(LocalBook::open(path).map_err(|e| e.to_string())?);
    *cached = Some((path.to_owned(), Arc::clone(&book)));
    Ok(book)
}

enum LookupMode {
    Read { exact: bool },
    Preview { diagnostics: bool },
}

fn lookup(
    state: &State,
    id: &str,
    word: &str,
    mode: LookupMode,
    embed_remote_audio: bool,
) -> Result<Value> {
    let source = source_for(state, id)?;
    let (_, remote) = id.split_once(':').ok_or("Select a dictionary first")?;
    let url = source_url(source)?;
    let preview = matches!(mode, LookupMode::Preview { .. });
    let exact = !matches!(mode, LookupMode::Read { exact: false });
    let mut resource_errors = std::collections::BTreeSet::new();
    let normalized = wikit_base::util::normalize_word(word);
    let select_headword = |entries: &mut Vec<(String, String)>| {
        if exact {
            entries
                .retain(|(headword, _)| wikit_base::util::normalize_word(headword) == normalized);
        }
    };
    let (entries, style, script, base) = if url.scheme() == "file" {
        let path = url.to_file_path().map_err(|_| "Invalid dictionary path")?;
        let dict = open_local(state, source, &path)?;
        let base = Url::from_directory_path(path.parent().ok_or("Invalid path")?)
            .map_err(|_| "Invalid path")?
            .to_string();
        let mut entries = dict.lookup(word).map_err(|e| e.to_string())?;
        select_headword(&mut entries);
        for (_, html) in &mut entries {
            if let Some(rendered) = audio::rewrite(html, |key| {
                let data = dict.audio(key);
                if preview && data.is_none() && resource_errors.len() < 30 {
                    resource_errors.insert(format!("{key} · 未找到"));
                }
                Some(data.map_or_else(
                    || "data:audio/wav;base64,".into(),
                    |data| audio::data_url(key, &data),
                ))
            }) {
                *html = rendered;
            }
        }
        (
            entries,
            dict.style().to_owned(),
            dict.script().to_owned(),
            base,
        )
    } else {
        let query = [("word", word), ("dictname", remote)];
        let mut entries: Vec<(String, String)> = get(&url, "query", &query)?
            .json()
            .map_err(|e| e.to_string())?;
        select_headword(&mut entries);
        let mut resource = |operation, label| match get(&url, operation, &[("dictname", remote)])
            .and_then(|response| response.text().map_err(|e| e.to_string()))
        {
            Err(error) if preview => {
                resource_errors.insert(format!("{label} · {error}"));
                Ok(String::new())
            }
            result => result,
        };
        let style = resource("style", "词典 CSS")?;
        let script = resource("script", "词典 JavaScript")?;
        // New servers expose a per-dictionary media root; old servers keep the base URL.
        let asset_path = get(&url, "base", &[("dictname", remote)])
            .ok()
            .and_then(|r| r.text().ok());
        let mut base = url.clone();
        let _ = base.set_username("");
        let _ = base.set_password(None);
        let base_url = format!("{}/", base.as_str().trim_end_matches('/'));
        let asset_base = asset_path
            .and_then(|path| Url::parse(&base_url).ok()?.join(path.trim()).ok())
            .filter(|asset| asset.origin() == base.origin())
            .map(|asset| asset.to_string())
            .unwrap_or(base_url);
        let assets = Url::parse(&asset_base).map_err(|e| e.to_string())?;
        let fetch_audio = if !preview && !embed_remote_audio && url.username().is_empty() {
            None
        } else {
            Some(http()?)
        };
        let mut sounds = std::collections::HashMap::new();
        for (_, html) in &mut entries {
            if let Some(rendered) = audio::rewrite(html, |key| {
                let address = audio::asset_url(&assets, key)?;
                let Some(client) = &fetch_audio else {
                    return Some(address);
                };
                // WebViews do not inherit the Rust client's Basic credentials.
                // The media root above was constrained to this server's origin.
                Some(
                    sounds
                        .entry(key.to_owned())
                        .or_insert_with(|| {
                            use std::io::Read;
                            let request = client.get(address);
                            let request = if url.username().is_empty() {
                                request
                            } else {
                                request.basic_auth(url.username(), url.password())
                            };
                            let bytes = request
                                .send()
                                .and_then(|r| r.error_for_status())
                                .ok()
                                .and_then(|r| {
                                    let mut bytes = Vec::new();
                                    let limit = wikit_base::dictionary::MAX_FILE_BYTES;
                                    r.take(limit + 1).read_to_end(&mut bytes).ok()?;
                                    (bytes.len() as u64 <= limit).then_some(bytes)
                                });
                            if preview
                                && bytes.as_ref().is_none_or(Vec::is_empty)
                                && resource_errors.len() < 30
                            {
                                resource_errors.insert(format!("{key} · 加载失败"));
                            }
                            audio::data_url(key, bytes.as_deref().unwrap_or_default())
                        })
                        .clone(),
                )
            }) {
                *html = rendered;
            }
        }
        (entries, style, script, asset_base)
    };
    let mut seen = std::collections::HashSet::new();
    let entries: Vec<_> = entries
        .into_iter()
        .filter(|(word, _)| seen.insert(word.clone()))
        .collect();
    let candidates = if !exact
        && (entries.len() > 1
            || entries.first().is_some_and(|(headword, _)| {
                wikit_base::util::normalize_word(headword) != normalized
            })) {
        entries
            .iter()
            .map(|(word, html)| crate::LookupCandidate {
                word: word.clone(),
                excerpt: wikit_base::util::dictionary_excerpt(html),
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut body = String::new();
    let preview_script = if let LookupMode::Preview { diagnostics } = mode {
        let visible = diagnostics || !resource_errors.is_empty();
        let heading = if resource_errors.is_empty() {
            "资源诊断"
        } else {
            "预览资源错误"
        };
        let message = if resource_errors.is_empty() {
            "当前词条未报告资源错误。"
        } else {
            "基础释义仍可查看。请检查资源路径和文件名大小写。"
        };
        body.push_str(&format!(
            "<details id=\"wikit-resource-diagnostics\" open{}><summary>{heading}</summary><p>{message}</p><ul>",
            if visible { "" } else { " hidden" }
        ));
        for error in resource_errors {
            body.push_str(&format!("<li>{}</li>", escape(&error)));
        }
        body.push_str("</ul></details>");
        format!("<script>{}</script>", include_str!("service/preview.js"))
    } else {
        String::new()
    };
    for (headword, meaning) in &entries {
        body.push_str(&format!(
            "<article><h2>{}</h2>{meaning}</article>",
            escape(headword)
        ));
    }
    if entries.is_empty() {
        body.push_str("<p>No matching entry. Try another spelling.</p>");
    }
    let audio_script = include_str!("service/audio.js");
    let night = include_str!("service/night.css");
    let defaults = state.reading.stylesheet();
    let notices = ".wikit-pronunciation-error:not([hidden]), #wikit-resource-diagnostics:not([hidden]) { margin: 0 0 1rem; padding: .75rem 1rem; border: 1px solid currentColor; border-radius: .5rem; font-size: 90%; } #wikit-resource-diagnostics p { margin: .5rem 0; }";
    let style = if state.reading.preserve_dictionary_style {
        style
    } else {
        String::new()
    };
    let html = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><base href="{}">{preview_script}<style>{defaults}{notices}</style><style>{style}</style><style id="wikit-night" media="(prefers-color-scheme: dark)">{night}</style></head><body>{body}<script>{audio_script}</script><script>{script}</script></body></html>"#,
        escape(&base)
    );
    Ok(
        json!({"word": word, "dictionary": id, "count": entries.len(), "html": html, "baseUrl": base, "candidates": candidates}),
    )
}

pub fn dispatch(root: &Path, payload: &str) -> Result<String> {
    let request: Request = serde_json::from_str(payload).map_err(|e| e.to_string())?;
    serde_json::to_string(&execute(root, request)?).map_err(|e| e.to_string())
}

pub fn execute(root: &Path, request: Request) -> Result<Value> {
    execute_for_view(root, request, false)
}

pub(super) fn execute_for_view(
    root: &Path,
    request: Request,
    embed_remote_audio: bool,
) -> Result<Value> {
    if matches!(&request, Request::ImportProgress) {
        return Ok(json!(crate::ImportStatus {
            progress: imports::progress(root)
        }));
    }
    let _transaction = TRANSACTIONS
        .lock()
        .map_err(|_| "Settings transaction failed")?;
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut state = read_state(root)?;
    let mut changed = true;
    let mut imported = None;
    let mut import_operation = None;
    let exact = matches!(&request, Request::LookupHeadword { .. });
    let value = match request {
        Request::ImportProgress => unreachable!("read before locking state"),
        Request::Snapshot => {
            changed = false;
            snapshot(&state, root)
        }
        Request::AddSource { source } => {
            let source = source_url(&source)?.to_string();
            if state.sources.contains(&source) {
                changed = false;
                snapshot(&state, root)
            } else {
                let mut added = source_dictionaries(&state, &source)?;
                let (mut dictionaries, errors) = catalog(&state);
                dictionaries.append(&mut added);
                state.sources.push(source);
                snapshot_with_catalog(&state, root, dictionaries, errors)
            }
        }
        Request::RemoveSource { index } => {
            remove_source(&mut state, index)?;
            snapshot(&state, root)
        }
        Request::DictionaryDetails { dictionary } => {
            changed = false;
            json!(details::open(&state, &dictionary)?)
        }
        Request::RemoveDictionarySource { dictionary } => {
            let source = source_for(&state, &dictionary)?;
            let index = state
                .sources
                .iter()
                .position(|item| item == source)
                .ok_or("Source no longer exists")?;
            remove_source(&mut state, index)?;
            snapshot(&state, root)
        }
        Request::Select { dictionary } => {
            state.selected = dictionary;
            json!({"ok":true})
        }
        Request::Lookup { dictionary, word } | Request::LookupHeadword { dictionary, word } => {
            let word = word.trim().to_owned();
            if word.is_empty() {
                return Err("Enter a word to look up".into());
            }
            if word.len() > 512 {
                return Err("Search text is too long".into());
            }
            let result = lookup(
                &state,
                &dictionary,
                &word,
                LookupMode::Read { exact },
                embed_remote_audio,
            )?;
            state.selected = dictionary.clone();
            let bookmark = Bookmark { dictionary, word };
            state.history.retain(|b| b != &bookmark);
            state.history.insert(0, bookmark);
            state.history.truncate(MAX_HISTORY);
            result
        }
        Request::PreviewLookup {
            dictionary,
            word,
            diagnostics,
        } => {
            changed = false;
            let word = word.trim();
            if word.is_empty() || word.len() > 512 {
                return Err("Enter a preview word of up to 512 bytes".into());
            }
            lookup(
                &state,
                &dictionary,
                word,
                LookupMode::Preview { diagnostics },
                embed_remote_audio,
            )?
        }
        Request::Favorite { dictionary, word } => {
            let bookmark = Bookmark { dictionary, word };
            if state.favorites.contains(&bookmark) {
                state.favorites.retain(|b| b != &bookmark);
            } else {
                state.favorites.insert(0, bookmark);
            }
            json!({"favorites": state.favorites})
        }
        Request::ClearHistory => {
            state.history.clear();
            json!({"ok": true})
        }
        Request::SaveNotes { notes } => {
            state.notes = notes;
            json!({"ok":true})
        }
        Request::SaveWordNote {
            id,
            title,
            text,
            entry,
        } => {
            let note = reading::save_note(&mut state.word_notes, id, title, text, entry)?;
            json!(note)
        }
        Request::SaveReadingPreferences { preferences } => {
            preferences.validate()?;
            state.reading = preferences;
            json!({"ok":true})
        }
        Request::Appearance { appearance } => {
            if !matches!(appearance.as_str(), "system" | "light" | "dark") {
                return Err("Invalid appearance".into());
            }
            state.appearance = appearance;
            json!({"ok":true})
        }
        Request::Import { source } => {
            let operation = import_operation.insert(imports::Operation::start(root));
            let registration =
                imported.insert(imports::source(root, &source, &mut state, operation)?);
            imported_snapshot(&state, root, registration)
        }
        Request::ImportFiles { paths } => {
            let operation = import_operation.insert(imports::Operation::start(root));
            let registration =
                imported.insert(imports::files(root, paths, false, &mut state, operation)?);
            imported_snapshot(&state, root, registration)
        }
        Request::Preview { path } => {
            changed = false;
            let path = PathBuf::from(path);
            let path = if path.is_dir() {
                path.join("index.html")
            } else {
                path
            };
            let html = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let base = Url::from_directory_path(path.parent().ok_or("Invalid preview path")?)
                .map_err(|_| "Invalid preview path")?;
            json!({"html": html, "baseUrl": base.as_str()})
        }
    };
    if changed || !root.join("client.json").exists() {
        save(root, &state)?;
    }
    if let Some(registration) = imported {
        let _ = registration.stage.keep();
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(root: &Path, payload: Value) -> Value {
        serde_json::from_str(&dispatch(root, &payload.to_string()).unwrap()).unwrap()
    }
    fn fixture(root: &Path, name: &str) -> PathBuf {
        let source = root.join(format!("{name}.txt"));
        fs::write(&source, "hello\n<p>Hello world</p>\n</>\n").unwrap();
        LocalDictionary::create(&source, Some(root.join(format!("{name}.wikit")))).unwrap()
    }
    fn clean() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        save(
            root.path(),
            &State {
                appearance: "system".into(),
                ..Default::default()
            },
        )
        .unwrap();
        root
    }
    #[test]
    fn preview_keeps_definition_when_audio_is_missing_without_recording_history() {
        let root = clean();
        let path = root.path().join("Voices.mdx");
        fs::write(&path, include_bytes!("../tests/fixtures/audio/Voices.mdx")).unwrap();
        let imported = call(root.path(), json!({"action":"importFiles", "paths":[path]}));
        let dictionary = imported["importedDictionary"].as_str().unwrap();
        let preview = call(
            root.path(),
            json!({"action":"previewLookup", "dictionary":dictionary, "word":"hello"}),
        );
        let html = preview["html"].as_str().unwrap();
        assert!(html.contains("A spoken greeting"));
        assert!(html.contains("预览资源错误") && html.contains("未找到"));
        let snapshot = call(root.path(), json!({"action":"snapshot"}));
        assert!(snapshot["history"].as_array().unwrap().is_empty());
        assert_eq!(snapshot["selected"], imported["selected"]);
    }
    #[test]
    fn word_notes_keep_same_named_sources_distinct_and_preserve_legacy_text() {
        let root = clean();
        let root = root.path();
        call(
            root,
            json!({"action":"saveNotes", "notes":"Previous notebook"}),
        );
        let local = json!({"dictionary":"local:book", "word":"hello"});
        let online = json!({"dictionary":"remote:book", "word":"hello"});
        let first = call(
            root,
            json!({
                "action":"saveWordNote", "title":"Local word", "text":"First entry", "entry":local,
            }),
        );
        let second = call(
            root,
            json!({
                "action":"saveWordNote", "title":"Online word", "text":"Second entry", "entry":online,
            }),
        );
        assert_ne!(first["id"], second["id"]);
        let edited = call(
            root,
            json!({
                "action":"saveWordNote", "id":first["id"], "title":"Local edited", "text":"Revised entry",
            }),
        );
        assert_eq!(edited["entry"], local);
        let revived = call(root, json!({"action":"snapshot"}));
        assert_eq!(revived["notes"], "Previous notebook");
        assert_eq!(revived["wordNotes"], json!([edited, second]));
        let missing = execute(
            root,
            Request::SaveWordNote {
                id: Some(42),
                title: "Unknown".into(),
                text: "Unknown".into(),
                entry: None,
            },
        );
        assert!(missing.is_err());
        assert_eq!(
            call(root, json!({"action":"snapshot"}))["wordNotes"],
            revived["wordNotes"]
        );
    }

    #[test]
    fn reading_preferences_survive_restart_and_change_rendered_entry() {
        let root = clean();
        let root = root.path();
        let dictionary = fixture(root, "reader");
        let snapshot = call(root, json!({"action":"import","source":dictionary}));
        let id = &snapshot["dictionaries"][0]["id"];
        let preferences = json!({
            "fontSize":22, "lineSpacing":20, "preserveDictionaryStyle":false, "bilingualExamples":false,
        });
        call(
            root,
            json!({"action":"saveReadingPreferences","preferences":preferences}),
        );
        assert_eq!(
            call(root, json!({"action":"snapshot"}))["reading"],
            preferences
        );
        let entry = call(
            root,
            json!({"action":"lookup", "dictionary":id, "word":"hello"}),
        );
        let html = entry["html"].as_str().unwrap();
        assert!(html.contains("font-size:22px;line-height:2.0"));
        assert!(
            html.contains(
                "[data-example-translation],.example-translation{display:none!important}"
            )
        );
        assert!(html.contains("Hello world"));
        let invalid = execute(
            root,
            Request::SaveReadingPreferences {
                preferences: ReadingPreferences {
                    font_size: 255,
                    ..Default::default()
                },
            },
        );
        assert!(invalid.is_err());
        assert_eq!(
            call(root, json!({"action":"snapshot"}))["reading"],
            preferences
        );
    }

    #[test]
    fn import_lookup_favorite_and_restart() {
        let root = clean();
        let dictionary = fixture(root.path(), "demo");
        let snapshot = call(root.path(), json!({"action":"import", "source":dictionary}));
        let id = snapshot["dictionaries"][0]["id"].as_str().unwrap();
        assert!(
            snapshot["sources"][0]
                .as_str()
                .unwrap()
                .contains("dictionaries/")
        );
        // The imported copy survives removal of the original.
        fs::remove_file(dictionary).unwrap();
        let result = call(
            root.path(),
            json!({"action":"lookup", "dictionary":id, "word":"hello"}),
        );
        assert!(result["html"].as_str().unwrap().contains("Hello world"));
        call(
            root.path(),
            json!({"action":"favorite", "dictionary":id, "word":"hello"}),
        );
        call(
            root.path(),
            json!({"action":"saveNotes", "notes":"例句与笔记"}),
        );
        let restored = read_state(root.path()).unwrap();
        assert_eq!(restored.history.len(), 1);
        assert_eq!(restored.favorites.len(), 1);
        assert_eq!(restored.notes, "例句与笔记");
        call(
            root.path(),
            json!({"action":"favorite", "dictionary":id, "word":"hello"}),
        );
        assert!(read_state(root.path()).unwrap().favorites.is_empty());
    }
    #[test]
    fn removing_source_preserves_other_dictionary_references() {
        let root = clean();
        for name in ["first", "second"] {
            let file = fixture(root.path(), name);
            call(root.path(), json!({"action":"addSource", "source":file}));
        }
        let snapshot = call(root.path(), json!({"action":"snapshot"}));
        let id = snapshot["dictionaries"][1]["id"].as_str().unwrap();
        call(
            root.path(),
            json!({"action":"favorite", "dictionary":id, "word":"hello"}),
        );
        let next = call(root.path(), json!({"action":"removeSource", "index":0}));
        assert_eq!(next["dictionaries"][0]["id"], id);
        assert_eq!(next["favorites"][0]["dictionary"], id);
    }
    #[test]
    fn local_details_report_real_companions_and_remove_the_correct_source() {
        let root = clean();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio");
        let first = fixture(root.path(), "first");
        call(root.path(), json!({"action":"addSource", "source":first}));
        let library = call(
            root.path(),
            json!({"action":"addSource", "source":fixtures.join("Voices.mdx")}),
        );
        let id = library["dictionaries"][1]["id"].as_str().unwrap();
        let detail = call(
            root.path(),
            json!({"action":"dictionaryDetails", "dictionary":id}),
        );
        assert_eq!(detail["name"], "Voices");
        assert_eq!(detail["filename"], "Voices.mdx");
        assert_eq!(detail["format"], "MDX");
        assert_eq!(detail["companions"], json!(["Voices.mdd"]));
        assert_eq!(detail["sourceCount"], 1);
        assert_eq!(call(root.path(), json!({"action":"snapshot"})), library);
        // A list index captured before another source is removed is stale.
        call(root.path(), json!({"action":"removeSource", "index":0}));
        let remaining = call(
            root.path(),
            json!({"action":"removeDictionarySource", "dictionary":id}),
        );
        assert_eq!(remaining["dictionaries"], json!([]));
        assert!(fixtures.join("Voices.mdx").is_file());
    }
    #[test]
    fn download_progress_remains_readable_before_registration() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            sync::mpsc,
        };

        let root = clean();
        let other = clean();
        let book = fixture(other.path(), "Progress");
        let bytes = fs::read(book).unwrap();
        let size = bytes.len();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (connected, in_flight) = mpsc::channel();
        let (release, ready) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            connected.send(()).unwrap();
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(&bytes).unwrap();
        });
        let path = root.path().to_owned();
        let import = std::thread::spawn(move || {
            execute(
                &path,
                Request::Import {
                    source: format!("http://{address}/Progress.wikit"),
                },
            )
        });
        in_flight.recv_timeout(Duration::from_secs(5)).unwrap();
        let active = execute(root.path(), Request::ImportProgress).unwrap();
        let isolated = execute(other.path(), Request::ImportProgress).unwrap();
        release.send(()).unwrap();
        server.join().unwrap();
        let result = import.join().unwrap().unwrap();

        assert_eq!(active["progress"]["phase"], "checkingFiles");
        assert_eq!(active["progress"]["totalWords"], Value::Null);
        assert_eq!(isolated["progress"], Value::Null);
        assert_eq!(result["importStatistics"]["indexedWords"], 1);
        assert_eq!(result["importStatistics"]["bytes"], size);
        assert_eq!(
            execute(root.path(), Request::ImportProgress).unwrap()["progress"],
            Value::Null
        );
    }

    #[test]
    fn selecting_a_candidate_returns_only_its_entry() {
        let root = clean();
        let data = "canopycat";
        let home = root.path();
        fs::write(home.join("plants.dict"), data).unwrap();
        fs::write(home.join("plants.index"), "canopy\tA\tG\ncat\tG\tD\n").unwrap();
        let response = call(
            home,
            json!({"action":"import", "source":home.join("plants.index")}),
        );
        let id = response["importedDictionary"].as_str().unwrap();
        assert_eq!(response["dictionaries"][0]["id"], id);
        assert_eq!(response["importStatistics"]["indexedWords"], 2);
        assert_eq!(response["importStatistics"]["companionFiles"], 1);
        let found = call(
            home,
            json!({"action":"lookup", "dictionary":id, "word":"ca"}),
        );
        assert_eq!(
            found["candidates"],
            json!([{"word":"canopy","excerpt":"canopy"}, {"word":"cat","excerpt":"cat"}])
        );
        let picked = call(
            home,
            json!({"action":"lookupHeadword", "dictionary":id, "word":"cat"}),
        );
        assert_eq!(picked["count"], 1);
        assert_eq!(picked["candidates"], json!([]));
        assert!(picked["html"].as_str().unwrap().contains("<h2>cat</h2>"));
        assert!(!picked["html"].as_str().unwrap().contains("<h2>canopy</h2>"));
        let exact_only = call(
            home,
            json!({"action":"lookupHeadword", "dictionary":id, "word":"ca"}),
        );
        assert_eq!(exact_only["count"], 0);
        assert_eq!(
            wikit_base::util::dictionary_excerpt("<script>ignore()</script><b>用例</b> &amp; 示例"),
            "用例 & 示例"
        );
    }
    #[test]
    fn invalid_import_and_invalid_commands_preserve_settings() {
        let root = clean();
        let invalid = root.path().join("broken.wikit");
        fs::write(&invalid, "not a dictionary").unwrap();
        assert!(
            dispatch(
                root.path(),
                &json!({"action":"import", "source":invalid}).to_string()
            )
            .is_err()
        );
        assert!(read_state(root.path()).unwrap().sources.is_empty());
        assert!(
            dispatch(
                root.path(),
                r#"{"action":"appearance","appearance":"invalid"}"#
            )
            .is_err()
        );
        assert_eq!(read_state(root.path()).unwrap().appearance, "system");
        assert!(source_url("javascript:alert(1)").is_err());
        assert!(source_url("relative/path").is_err());
    }
    #[test]
    fn a_failed_new_connection_leaves_existing_sources_intact() {
        let root = clean();
        let file = fixture(root.path(), "existing");
        let before = call(root.path(), json!({"action":"addSource", "source":file}));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let source = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Write};
            let (mut socket, _) = listener.accept().unwrap();
            let mut incoming = BufReader::new(&socket);
            let mut line = String::new();
            loop {
                line.clear();
                assert!(incoming.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
            }
            socket
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
        });
        let failure = dispatch(
            root.path(),
            &json!({"action":"addSource", "source":source}).to_string(),
        );
        server.join().unwrap();
        assert!(failure.is_err());
        assert_eq!(call(root.path(), json!({"action":"snapshot"})), before);
    }
    #[test]
    fn remote_query_encodes_search_and_dictionary_names() {
        let base = Url::parse("https://user:secret@example.com/prefix/").unwrap();
        let url = endpoint(
            &base,
            "query",
            &[("word", "a&b 中文?"), ("dictname", "one/two & three")],
        );
        assert_eq!(url.path(), "/prefix/wikit/query");
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs["word"], "a&b 中文?");
        assert_eq!(pairs["dictname"], "one/two & three");
    }
    #[test]
    fn html_heading_is_escaped() {
        assert_eq!(
            escape("<img onerror='x'>&\""),
            "&lt;img onerror=&#39;x&#39;&gt;&amp;&quot;"
        );
    }
    #[test]
    fn history_is_bounded_and_preview_resolves_base_directory() {
        let root = clean();
        let file = fixture(root.path(), "demo");
        let result = call(root.path(), json!({"action":"addSource", "source":file}));
        let id = result["dictionaries"][0]["id"].as_str().unwrap();
        let mut state = read_state(root.path()).unwrap();
        state.history = (0..MAX_HISTORY)
            .map(|i| Bookmark {
                dictionary: id.into(),
                word: i.to_string(),
            })
            .collect();
        save(root.path(), &state).unwrap();
        call(
            root.path(),
            json!({"action":"lookup", "dictionary":id, "word":"hello"}),
        );
        assert_eq!(read_state(root.path()).unwrap().history.len(), MAX_HISTORY);
        let html = root.path().join("index.html");
        fs::write(&html, "<h1>Preview</h1>").unwrap();
        let preview = call(root.path(), json!({"action":"preview", "path":root.path()}));
        assert_eq!(preview["html"], "<h1>Preview</h1>");
        assert!(preview["baseUrl"].as_str().unwrap().starts_with("file://"));
    }
}
