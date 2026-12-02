//! Dictionary audio references, sidecar lookup and HTML playback URLs.
use crate::{dictionary::MAX_FILE_BYTES, mdict};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use html5ever::{
    Attribute, QualName, local_name, namespace_url, ns, parse_fragment, serialize,
    tendril::TendrilSink,
};
use markup5ever_rcdom::{NodeData, RcDom, SerializableHandle};
use percent_encoding::percent_decode_str;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

pub fn mime(key: &str) -> Option<&'static str> {
    match key.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "wav" | "wave" => Some("audio/wav"),
        "mp3" => Some("audio/mpeg"),
        "ogg" | "oga" | "opus" => Some("audio/ogg"),
        "aac" => Some("audio/aac"),
        "m4a" => Some("audio/mp4"),
        "flac" => Some("audio/flac"),
        "spx" => Some("audio/ogg"),
        _ => None,
    }
}

/// Archive keys have a leading backslash. URL decoding belongs to the HTML boundary only.
pub fn key(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches('/').trim_start_matches("./");
    if mime(path).is_none()
        || path.contains(':')
        || path.chars().any(char::is_control)
        || path.split('/').any(|s| s.is_empty() || s.starts_with('.'))
    {
        return None;
    }
    Some(path.to_owned())
}

fn reference(value: &str) -> Option<String> {
    let value = value.trim();
    let path = if value
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("sound://"))
    {
        &value[8..]
    } else {
        if value.starts_with(['/', '#']) || value.contains(':') {
            return None;
        }
        value
    };
    key(&percent_decode_str(path.split(['?', '#']).next()?)
        .decode_utf8()
        .ok()?)
}

pub fn disk_file(directory: &Path, key: &str) -> Option<PathBuf> {
    let root = directory.canonicalize().ok()?;
    let resolved = root.join(self::key(key)?).canonicalize().ok()?;
    let relative = resolved.strip_prefix(&root).ok()?.to_str()?;
    if self::key(relative).is_none() || !resolved.is_file() {
        return None;
    }
    Some(resolved)
}
pub(crate) fn control(key: &str) -> String {
    let src = key
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    format!(r#"<audio controls preload="none" src="{src}"></audio>"#)
}
pub fn data_url(key: &str, bytes: &[u8]) -> String {
    format!(
        "data:{};base64,{}",
        mime(key).unwrap_or("application/octet-stream"),
        STANDARD.encode(bytes)
    )
}
pub fn asset_url(base: &url::Url, key: &str) -> Option<String> {
    let mut url = base.clone();
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(key.split('/'));
    Some(url.to_string())
}
pub fn archive_matches(primary: &Path, other: &Path) -> bool {
    let Some(stem) = primary.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(name) = other.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_lowercase();
    let Some(suffix) = lower
        .strip_suffix(".mdd")
        .and_then(|s| s.strip_prefix(&stem.to_lowercase()))
    else {
        return false;
    };
    suffix.is_empty()
        || suffix
            .strip_prefix('.')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn archives(path: &Path) -> Result<HashMap<String, Arc<[u8]>>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(path.parent().unwrap())? {
        let entry = entry?;
        if entry.file_type()?.is_file() && archive_matches(path, &entry.path()) {
            files.push(entry.path());
        }
    }
    files.sort();
    let mut sounds = HashMap::new();
    let mut total = 0u64;
    for file in files {
        mdict::read_mdd(&file, |name, bytes| {
            if let Some(key) = key(&name) {
                total = total.saturating_add(bytes.len() as u64);
                if total <= MAX_FILE_BYTES {
                    sounds
                        .entry(key.to_lowercase())
                        .or_insert_with(|| Arc::from(bytes));
                }
            }
        })?;
        ensure!(total <= MAX_FILE_BYTES, "Audio archives exceed 512 MiB");
    }
    Ok(sounds)
}

/// Return the original markup when no attributes were rewritten. A resolver returning None
/// can collect references without changing the fragment.
pub fn rewrite(html: &str, mut resolve: impl FnMut(&str) -> Option<String>) -> Option<String> {
    if !html.contains('<')
        || !html
            .as_bytes()
            .windows(3)
            .any(|w| w.eq_ignore_ascii_case(b"hre") || w.eq_ignore_ascii_case(b"src"))
    {
        return None;
    }
    let dom = parse_fragment(
        RcDom::default(),
        Default::default(),
        QualName::new(None, ns!(html), local_name!("body")),
        vec![],
    )
    .one(html);
    let root = dom.document.children.borrow().first()?.clone();
    let mut stack = vec![(root.clone(), false)];
    let mut changed = false;
    while let Some((node, in_audio)) = stack.pop() {
        let is_audio =
            matches!(&node.data,NodeData::Element{name,..} if name.local.as_ref()=="audio");
        stack.extend(node.children.borrow().iter().map(|n| (n.clone(), is_audio)));
        let NodeData::Element { name, attrs, .. } = &node.data else {
            continue;
        };
        let anchor = name.local.as_ref() == "a";
        let attr = match name.local.as_ref() {
            "a" => "href",
            "audio" => "src",
            "source" if in_audio => "src",
            _ => continue,
        };
        let mut attrs = attrs.borrow_mut();
        let Some(source) = attrs.iter_mut().find(|a| a.name.local.as_ref() == attr) else {
            continue;
        };
        let value = source.value.as_ref();
        if let Some(key) = reference(value) {
            let Some(url) = resolve(&key) else { continue };
            source.value = url.into();
        } else if !(anchor
            && (value.starts_with("data:audio/")
                || url::Url::parse(value).is_ok_and(|u| {
                    matches!(u.scheme(), "http" | "https") && mime(u.path()).is_some()
                })))
        {
            continue;
        }
        if anchor {
            attrs.push(Attribute {
                name: QualName::new(None, ns!(), "data-wikit-audio".into()),
                value: "".into(),
            });
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    let mut output = Vec::new();
    serialize(
        &mut output,
        &SerializableHandle::from(root),
        Default::default(),
    )
    .ok()?;
    String::from_utf8(output).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_audio_rewrites_to_media_and_safe_references() {
        let mut keys = Vec::new();
        let html = r#"<script>var example='<a href="not-real.mp3">'</script><video><source src="movie.mp4"></video><a href="sound://%2e%2e/private.mp3">skip</a><a href="sound://En%20US\Hello.mp3">US</a><audio src="voice.wav"></audio>"#;
        rewrite(html, |key| {
            keys.push(key.to_owned());
            None
        });
        keys.sort();
        assert_eq!(keys, ["En US/Hello.mp3", "voice.wav"]);
    }
    #[test]
    #[cfg(unix)]
    fn sidecar_symlinks_cannot_expose_other_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("private.toml"), "private").unwrap();
        std::os::unix::fs::symlink("private.toml", dir.path().join("hello.mp3")).unwrap();
        assert!(disk_file(dir.path(), "hello.mp3").is_none());
    }
}
