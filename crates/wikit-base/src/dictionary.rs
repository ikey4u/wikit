//! Explicit-path readers. A server retains its opened dictionaries across queries.
mod dictd;
mod stardict;
mod xdxf;

use crate::{
    error::{Context, WikitError, WikitResult},
    mdict, util,
    wikit::LocalDictionary,
};
use anyhow::{Result, ensure};
use flate2::read::MultiGzDecoder;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Wikit,
    Mdx,
    StarDict,
    Dictd,
    Xdxf,
}
impl Format {
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if name.ends_with(".xdxf.dz") {
            return Some(Self::Xdxf);
        }
        match name.rsplit_once('.')?.1 {
            "wikit" => Some(Self::Wikit),
            "mdx" => Some(Self::Mdx),
            "ifo" => Some(Self::StarDict),
            "index" => Some(Self::Dictd),
            "xdxf" => Some(Self::Xdxf),
            _ => None,
        }
    }

    /// Only same-stem companions belonging to this format are imported.
    pub fn companions(self) -> &'static [&'static str] {
        match self {
            Self::Mdx => &["mdd"],
            Self::StarDict => &["idx", "idx.gz", "dict", "dict.dz", "syn"],
            Self::Dictd => &["dict", "dict.dz"],
            _ => &[],
        }
    }
}

pub struct Dictionary {
    path: PathBuf,
    name: String,
    language: Option<String>,
    content: Content,
    audio: HashMap<String, Arc<[u8]>>,
}
enum Content {
    Wikit(LocalDictionary),
    Indexed(Entries),
}

#[derive(Default)]
struct Entries(BTreeMap<String, Vec<(String, Arc<str>)>>);
impl Entries {
    fn add(&mut self, word: &str, html: Arc<str>) {
        let key = util::normalize_word(word);
        if !key.is_empty() {
            self.0.entry(key).or_default().push((word.to_owned(), html));
        }
    }
    fn lookup(&self, query: String) -> Vec<(String, String)> {
        self.0
            .range(query.clone()..)
            .take_while(|(key, _)| key.starts_with(&query))
            .take(20)
            .map(|(_, senses)| {
                let html = senses
                    .iter()
                    .map(|(_, html)| html.as_ref())
                    .collect::<Vec<_>>()
                    .join("<hr>");
                (senses[0].0.clone(), html)
            })
            .collect()
    }
}

impl Dictionary {
    pub fn open(path: impl AsRef<Path>) -> WikitResult<Self> {
        let path = path.as_ref().canonicalize()?;
        // File URLs and older installations can point at a Wikit file without a suffix.
        let format = Format::from_path(&path).unwrap_or(Format::Wikit);
        let indexed = |(name, entries)| (name, Content::Indexed(entries));
        let mut language = None;
        let (name, content) = match format {
            Format::Wikit => {
                let book = LocalDictionary::load(&path)?;
                (book.head.name.clone(), Content::Wikit(book))
            }
            Format::Mdx => {
                let book =
                    mdict::parse_mdx(path.to_str().context("MDX path must be UTF-8")?, None)?;
                let name = book
                    .header
                    .get("Title")
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| {
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    });
                let mut entries = Entries::default();
                for (word, html) in mdict::lookup_entries(book.entries) {
                    entries.add(&word, html);
                }
                (name, Content::Indexed(entries))
            }
            Format::StarDict => indexed(stardict::open(&path)?),
            Format::Dictd => indexed(dictd::open(&path)?),
            Format::Xdxf => {
                let result = xdxf::open(&path)?;
                language = result.language;
                indexed((result.name, result.entries))
            }
        };
        let audio = if format == Format::Mdx {
            crate::audio::archives(&path)?
        } else {
            HashMap::new()
        };
        Ok(Self {
            audio,
            path,
            name,
            language,
            content,
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn style(&self) -> &str {
        match &self.content {
            Content::Wikit(d) => d.get_style(),
            _ => "",
        }
    }
    pub fn script(&self) -> &str {
        match &self.content {
            Content::Wikit(d) => d.get_script(),
            _ => "",
        }
    }
    pub fn audio(&self, key: &str) -> Option<Arc<[u8]>> {
        let key = crate::audio::key(key)?;
        if let Some(data) = self.audio.get(&key.to_lowercase()) {
            return Some(data.clone());
        }
        let path = crate::audio::disk_file(self.path.parent()?, &key)?;
        if path.metadata().ok()?.len() > MAX_FILE_BYTES {
            return None;
        }
        Some(std::fs::read(path).ok()?.into())
    }

    pub fn audio_references(&self) -> WikitResult<BTreeSet<String>> {
        let mut keys = BTreeSet::new();
        let mut collect = |html: &str| {
            crate::audio::rewrite(html, |key| {
                if !self.audio.contains_key(&key.to_lowercase()) {
                    keys.insert(key.to_owned());
                }
                None
            });
        };
        match &self.content {
            Content::Indexed(entries) => {
                for senses in entries.0.values() {
                    for (_, html) in senses {
                        collect(html);
                    }
                }
            }
            Content::Wikit(book) => book.visit_articles(&mut collect)?,
        }
        Ok(keys)
    }
    /// Distinct lookup keys, with merged senses counted once per key.
    pub fn indexed_words(&self) -> WikitResult<usize> {
        match &self.content {
            Content::Wikit(book) => book.indexed_words(),
            Content::Indexed(entries) => Ok(entries.0.len()),
        }
    }

    /// Inspect the prepared index without decoding the dictionary articles again.
    pub fn check_index(&self, mut checked: impl FnMut(usize)) -> WikitResult<()> {
        match &self.content {
            Content::Wikit(book) => book.check_index(checked),
            Content::Indexed(entries) => {
                for (index, (key, senses)) in entries.0.iter().enumerate() {
                    if key.is_empty() || senses.is_empty() {
                        return Err(WikitError::new("Invalid dictionary index"));
                    }
                    checked(index + 1);
                }
                Ok(())
            }
        }
    }

    /// Indexed audio resources supplied by MDict archives, after resolving duplicate keys.
    pub fn archived_audio_count(&self) -> usize {
        self.audio.len()
    }

    pub fn validate(&self) -> WikitResult<()> {
        if let Content::Wikit(book) = &self.content {
            book.lookup("")?;
        }
        Ok(())
    }
    pub fn lookup(&self, word: &str) -> WikitResult<Vec<(String, String)>> {
        let word = util::normalize_word(word);
        if word.is_empty() {
            return Ok(Vec::new());
        }
        match &self.content {
            Content::Wikit(d) => d.lookup(word),
            Content::Indexed(entries) => Ok(entries.lookup(word)),
        }
    }
}

fn read_file(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    let compressed = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dz") || e.eq_ignore_ascii_case("gz"));
    let reader: Box<dyn Read> = if compressed {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut bytes = Vec::new();
    reader.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_FILE_BYTES,
        "Dictionary component exceeds 512 MiB"
    );
    Ok(bytes)
}

fn companion(path: &Path, plain: &str, compressed: &str) -> Result<Vec<u8>> {
    let packed = path.with_extension(compressed);
    if packed.is_file() {
        return read_file(&packed);
    }
    read_file(&path.with_extension(plain))
        .with_context(|| format!("Missing or unreadable .{plain} or .{compressed} companion"))
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn plain(text: &str) -> String {
    escape(text).replace('\n', "<br>")
}
