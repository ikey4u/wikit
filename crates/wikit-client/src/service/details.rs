use super::{Result, State, open_local, source_dictionaries, source_for, source_url};
use serde::{Deserialize, Serialize};
use std::path::Path;
use wikit_base::{audio, dictionary::Format};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryDetails {
    pub id: String,
    pub name: String,
    pub server: Option<String>,
    pub filename: Option<String>,
    pub format: Option<String>,
    pub language: Option<String>,
    pub companions: Vec<String>,
    pub source_count: usize,
}

pub(super) fn open(state: &State, id: &str) -> Result<DictionaryDetails> {
    let source = source_for(state, id)?;
    let url = source_url(source)?;
    let books = source_dictionaries(state, source)?;
    let source_count = books.len();
    let book = books
        .into_iter()
        .find(|book| book.id == id)
        .ok_or("Dictionary is unavailable")?;
    let mut details = DictionaryDetails {
        id: book.id,
        name: book.name,
        server: book.server,
        filename: None,
        format: None,
        language: book.language,
        companions: Vec::new(),
        source_count,
    };
    if url.scheme() == "file" {
        let path = url.to_file_path().map_err(|_| "Invalid dictionary path")?;
        details.filename = filename(&path);
        let format = Format::from_path(&path).unwrap_or(Format::Wikit);
        if format == Format::Xdxf {
            details.language = open_local(state, source, &path)?
                .language()
                .map(str::to_owned);
        }
        details.format = Some(
            match format {
                Format::Wikit => "Wikit",
                Format::Mdx => "MDX",
                Format::StarDict => "StarDict",
                Format::Dictd => "DICT",
                Format::Xdxf => "XDXF",
            }
            .into(),
        );
        for ext in format.companions() {
            let sibling = path.with_extension(ext);
            if sibling.is_file() {
                details.companions.extend(filename(&sibling));
            }
        }
        if format == Format::Mdx
            && let Some(entries) = path.parent().and_then(|dir| dir.read_dir().ok())
        {
            for entry in entries.flatten() {
                let sibling = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_file())
                    && audio::archive_matches(&path, &sibling)
                {
                    details.companions.extend(filename(&sibling));
                }
            }
        }
        details.companions.sort_unstable();
        details.companions.dedup();
    }
    Ok(details)
}

fn filename(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}
