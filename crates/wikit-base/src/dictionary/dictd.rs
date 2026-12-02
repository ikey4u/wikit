//! DICT.org database: UTF-8 index with base-64 integers into the unpacked body.
use super::{Entries, companion, plain, read_file};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;

fn number(s: &str) -> Result<usize> {
    ensure!(!s.is_empty(), "Empty dictd number");
    s.bytes().try_fold(0usize, |n, b| {
        let digit = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => bail!("Invalid dictd offset digit"),
        };
        n.checked_mul(64)
            .and_then(|n| n.checked_add(digit.into()))
            .context("dictd offset overflow")
    })
}
pub(super) fn open(path: &Path) -> Result<(String, Entries)> {
    let data = companion(path, "dict", "dict.dz")?;
    let index = String::from_utf8(read_file(path)?)?;
    let mut entries = Entries::default();
    let mut name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    for line in index.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.split('\t');
        let word = fields.next().unwrap_or_default();
        let offset = number(fields.next().context("Missing dictd offset")?)?;
        let size = number(fields.next().context("Missing dictd length")?)?;
        let end = offset.checked_add(size).context("dictd length overflow")?;
        let body = std::str::from_utf8(
            data.get(offset..end)
                .context("dictd entry outside data file")?,
        )?;
        if word.starts_with("00-database-") || word.starts_with("00database") {
            if matches!(word, "00-database-short" | "00databaseshort") {
                if let Some(title) = body
                    .lines()
                    .map(str::trim)
                    .find(|s| !s.is_empty() && *s != word)
                {
                    name = title.to_owned();
                }
            }
        } else {
            entries.add(word, plain(body.trim_end()).into());
        }
    }
    ensure!(!entries.0.is_empty(), "No entries in dictd index");
    Ok((name, entries))
}
