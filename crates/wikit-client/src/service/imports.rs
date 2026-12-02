use super::{Result, State, http};
use std::collections::HashMap;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use url::Url;
use wikit_base::audio;
use wikit_base::dictionary::{Dictionary, Format, MAX_FILE_BYTES};

struct Import {
    stage: tempfile::TempDir,
    remaining: u64,
}

impl Import {
    fn new(root: &Path) -> Result<Self> {
        let directory = root.join("dictionaries");
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let stage = tempfile::Builder::new()
            .prefix("book-")
            .tempdir_in(directory)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stage,
            remaining: MAX_FILE_BYTES,
        })
    }

    fn copy(&mut self, name: &std::ffi::OsStr, input: impl Read) -> Result<()> {
        let path = self.stage.path().join(name);
        fs::create_dir_all(path.parent().ok_or("Invalid destination")?)
            .map_err(|e| e.to_string())?;
        let mut target = fs::File::create_new(path).map_err(|e| e.to_string())?;
        let size = io::copy(&mut input.take(self.remaining + 1), &mut target)
            .map_err(|e| e.to_string())?;
        self.remaining = self
            .remaining
            .checked_sub(size)
            .ok_or("Dictionary exceeds 512 MiB")?;
        Ok(())
    }

    fn local(&mut self, path: &Path) -> Result<()> {
        let name = path.file_name().ok_or("Missing filename")?;
        self.copy(name, fs::File::open(path).map_err(|e| e.to_string())?)
    }

    fn book(&self, primary: &Path) -> Result<Dictionary> {
        Dictionary::open(
            self.stage
                .path()
                .join(primary.file_name().ok_or("Missing filename")?),
        )
        .map_err(|e| format!("Cannot open dictionary: {e:#}"))
    }

    fn finish(
        self,
        primary: &Path,
        book: Dictionary,
        state: &mut State,
    ) -> Result<tempfile::TempDir> {
        let path = self
            .stage
            .path()
            .join(primary.file_name().ok_or("Missing filename")?);
        book.validate()
            .map_err(|e| format!("Invalid dictionary: {e}"))?;
        let source = Url::from_file_path(&path)
            .map_err(|_| "Invalid dictionary path")?
            .to_string();
        state.titles.insert(source.clone(), book.name().to_owned());
        state.sources.push(source);
        Ok(self.stage)
    }
}

pub(super) fn files(
    root: &Path,
    paths: Vec<PathBuf>,
    discover: bool,
    state: &mut State,
) -> Result<tempfile::TempDir> {
    let recognized: Vec<_> = paths
        .iter()
        .filter(|p| Format::from_path(p).is_some())
        .collect();
    let primary = match recognized.as_slice() {
        [p] => *p,
        [] if paths.len() == 1 => &paths[0], // Older Wikit files can have no suffix.
        _ => return Err("Select the files for one dictionary, including its main file".into()),
    };
    let mut import = Import::new(root)?;
    import.local(primary)?;
    let extensions = Format::from_path(primary)
        .unwrap_or(Format::Wikit)
        .companions();
    let companions: Vec<_> = extensions
        .iter()
        .map(|ext| primary.with_extension(ext))
        .collect();
    let mdx = Format::from_path(primary) == Some(Format::Mdx);
    let parent = primary
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut audio_files = Vec::new();
    for path in paths.iter().filter(|p| *p != primary) {
        if companions.iter().any(|c| c.file_name() == path.file_name())
            || (mdx && audio::archive_matches(primary, path))
        {
            import.local(path)?;
        } else if path.to_str().and_then(audio::mime).is_some() {
            audio_files.push(path);
        } else {
            return Err(format!("Unexpected companion: {}", path.display()));
        }
    }
    if discover {
        for path in companions.iter().filter(|p| p.is_file()) {
            import.local(path)?;
        }
        if mdx {
            for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                if audio::archive_matches(primary, &path)
                    && !companions.iter().any(|p| p.file_name() == path.file_name())
                    && entry.file_type().map_err(|e| e.to_string())?.is_file()
                {
                    import.local(&path)?;
                }
            }
        }
    }
    let book = import.book(primary)?;
    if discover || !audio_files.is_empty() {
        let keys = book.audio_references().map_err(|e| e.to_string())?;
        let mut by_name = HashMap::new();
        for key in &keys {
            let path = Path::new(key);
            by_name
                .entry(path.file_name())
                .or_insert_with(Vec::new)
                .push(path);
        }
        let mut selected = HashMap::new();
        for path in audio_files {
            let Some(candidates) = by_name.get(&path.file_name()) else {
                continue;
            };
            let relative=match candidates.as_slice(){
                [only]=>*only,
                multiple=>multiple.iter().copied().filter(|k|path.ends_with(k)).max_by_key(|k|k.components().count())
                    .ok_or_else(||format!("Multiple entries reference {}. Import from the original folder or select the matching MDD.",path.display()))?,
            };
            if selected.insert(relative, path).is_some() {
                return Err(format!(
                    "Multiple files selected for {}",
                    relative.display()
                ));
            }
        }
        for key in &keys {
            let relative = Path::new(key);
            let source = match selected.get(relative) {
                Some(path) => Some((*path).clone()),
                None if discover => audio::disk_file(parent, key),
                None => None,
            };
            if let Some(source) = source {
                import.copy(
                    relative.as_os_str(),
                    fs::File::open(source).map_err(|e| e.to_string())?,
                )?;
            }
        }
    }
    import.finish(primary, book, state)
}

pub(super) fn source(root: &Path, source: &str, state: &mut State) -> Result<tempfile::TempDir> {
    if source.starts_with("https://") || source.starts_with("http://") {
        let url = Url::parse(source).map_err(|e| e.to_string())?;
        let segment = url
            .path_segments()
            .and_then(|mut s| s.next_back())
            .unwrap_or("");
        let name = match segment {
            "" | "." | ".." => "download.wikit",
            name => name,
        };
        let primary = Path::new(name);
        if primary.file_name().and_then(|s| s.to_str()) != Some(name) {
            return Err("Invalid download filename".into());
        }
        let client = http()?;
        let response = client
            .get(url.clone())
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?;
        let mut import = Import::new(root)?;
        import.copy(primary.as_os_str(), response)?;
        let companions = Format::from_path(primary)
            .unwrap_or(Format::Wikit)
            .companions();
        for extension in companions {
            let sibling = primary.with_extension(extension);
            let sibling_name = sibling.to_str().ok_or("Invalid companion filename")?;
            let mut sibling_url = url.clone();
            let (parent, _) = url.path().rsplit_once('/').ok_or("Invalid download path")?;
            sibling_url.set_path(&format!("{parent}/{sibling_name}"));
            let response = client.get(sibling_url).send().map_err(|e| e.to_string())?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                continue;
            }
            import.copy(
                sibling.as_os_str(),
                response.error_for_status().map_err(|e| e.to_string())?,
            )?;
        }
        if Format::from_path(primary) == Some(Format::Mdx)
            && import
                .stage
                .path()
                .join(primary.with_extension("mdd"))
                .is_file()
        {
            let mut previous = primary.with_extension("mdd");
            for volume in 1.. {
                let previous_path = import.stage.path().join(&previous);
                let mut header = [0u8; 8];
                fs::File::open(&previous_path)
                    .and_then(|mut f| f.read_exact(&mut header))
                    .map_err(|_| "Invalid MDD volume")?;
                if header[4..6] != [b'<', 0] && header[4..6] != [0xff, 0xfe] {
                    return Err("Downloaded MDD file has no resource header".into());
                }
                let sibling = primary.with_extension(format!("{volume}.mdd"));
                let mut src = url.clone();
                let (parent, _) = url.path().rsplit_once('/').ok_or("Invalid URL")?;
                src.set_path(&format!("{parent}/{}", sibling.display()));
                let response = client.get(src).send().map_err(|e| e.to_string())?;
                if response.status() == reqwest::StatusCode::NOT_FOUND {
                    break;
                }
                import.copy(
                    sibling.as_os_str(),
                    response.error_for_status().map_err(|e| e.to_string())?,
                )?;
                if fs::metadata(&previous_path)
                    .map_err(|e| e.to_string())?
                    .len()
                    == fs::metadata(import.stage.path().join(&sibling))
                        .map_err(|e| e.to_string())?
                        .len()
                {
                    // Some download hosts return the same default object for every missing URL.
                    let prev = fs::read(previous_path).map_err(|e| e.to_string())?;
                    let next =
                        fs::read(import.stage.path().join(&sibling)).map_err(|e| e.to_string())?;
                    if prev == next {
                        return Err("Download host returned a repeated MDD volume".into());
                    }
                }
                previous = sibling;
            }
        }
        let book = import.book(primary)?;
        let directory = url.join(".").map_err(|e| e.to_string())?;
        for key in book.audio_references().map_err(|e| e.to_string())? {
            let address = audio::asset_url(&directory, &key).ok_or("Invalid audio reference")?;
            let mut src = Url::parse(&address).map_err(|e| e.to_string())?;
            src.set_query(url.query());
            let response = client.get(src).send().map_err(|e| e.to_string())?;
            if response.status() != reqwest::StatusCode::NOT_FOUND {
                import.copy(
                    Path::new(&key).as_os_str(),
                    response.error_for_status().map_err(|e| e.to_string())?,
                )?;
            }
        }
        return import.finish(primary, book, state);
    }
    let path = if source.starts_with("file://") {
        Url::parse(source)
            .map_err(|e| e.to_string())?
            .to_file_path()
            .map_err(|_| "Invalid file path")?
    } else {
        PathBuf::from(source)
    };
    files(root, vec![path], true, state)
}
