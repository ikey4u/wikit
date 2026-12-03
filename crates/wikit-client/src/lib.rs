//! Framework-independent client operations shared by desktop and mobile.
mod service;
pub use service::{
    Bookmark, Dictionary, DictionaryDetails, ImportPhase, ImportProgress, ImportStatistics,
    ReadingPreferences, Request, WordNote, dispatch, execute,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub dictionaries: Vec<Dictionary>,
    pub errors: Vec<String>,
    pub sources: Vec<String>,
    pub selected: String,
    pub history: Vec<Bookmark>,
    pub favorites: Vec<Bookmark>,
    pub notes: String,
    #[serde(default)]
    pub word_notes: Vec<WordNote>,
    #[serde(default)]
    pub reading: ReadingPreferences,
    pub appearance: String,
    pub data_directory: String,
    #[serde(default)]
    pub imported_dictionary: Option<String>,
    #[serde(default)]
    pub import_statistics: Option<ImportStatistics>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct ImportStatus {
    pub progress: Option<ImportProgress>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub html: String,
    pub base_url: String,
    pub word: String,
    pub dictionary: String,
    pub count: usize,
    #[serde(default)]
    pub candidates: Vec<LookupCandidate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LookupCandidate {
    pub word: String,
    pub excerpt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlPage {
    pub html: String,
    pub base_url: String,
}

/// A client owns its platform-provided private data location, not a UI runtime.
#[derive(Clone)]
pub struct Client {
    pub directory: PathBuf,
}

impl Client {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Custom-origin readers cannot load media directly from private HTTP origins.
    pub fn request_for_custom_origin<T: DeserializeOwned>(
        &self,
        request: Request,
    ) -> Result<T, String> {
        serde_json::from_value(service::execute_for_view(&self.directory, request, true)?)
            .map_err(|e| e.to_string())
    }

    /// Blocking disk/network operation: callers schedule this off the UI thread.
    pub fn request<T: DeserializeOwned>(&self, request: Request) -> Result<T, String> {
        serde_json::from_value(execute(&self.directory, request)?).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_desktop_and_json_mobile_share_persisted_state() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("client.json"),
            r#"{"sources":[],"appearance":"system"}"#,
        )
        .unwrap();
        let client = Client::new(root.path().to_owned());
        let initial: Snapshot = client.request(Request::Snapshot).unwrap();
        assert!(initial.sources.is_empty());
        let _: serde_json::Value = client
            .request(Request::SaveNotes {
                notes: "Shared notes 中文".into(),
            })
            .unwrap();
        let mobile: Snapshot =
            serde_json::from_str(&dispatch(root.path(), r#"{"action":"snapshot"}"#).unwrap())
                .unwrap();
        assert_eq!(mobile.notes, "Shared notes 中文");
        dispatch(
            root.path(),
            r#"{"action":"appearance","appearance":"dark"}"#,
        )
        .unwrap();
        let restarted: Snapshot = Client::new(root.path().to_owned())
            .request(Request::Snapshot)
            .unwrap();
        assert_eq!(restarted.appearance, "dark");
        assert_eq!(restarted.notes, mobile.notes);
    }
}
