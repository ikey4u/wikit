//! StarDict 2.4.2 / 3.0.0. Offsets and lengths are big-endian; .syn points into .idx by ordinal.
use super::{Entries, companion, plain, read_file, xdxf};
use anyhow::{Context, Result, ensure};
use std::{collections::HashMap, path::Path, sync::Arc};

fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8]> {
    let (value, rest) = input
        .split_at_checked(len)
        .context("Truncated StarDict record")?;
    *input = rest;
    Ok(value)
}
fn nul<'a>(input: &mut &'a [u8]) -> Result<&'a [u8]> {
    let len = input
        .iter()
        .position(|&b| b == 0)
        .context("Unterminated StarDict string")?;
    Ok(&take(input, len + 1)?[..len])
}
fn u32be(input: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_be_bytes(take(input, 4)?.try_into()?))
}

fn fields(mut data: &[u8], sequence: &[u8]) -> Result<String> {
    let mut types = sequence.iter().copied().peekable();
    let mut html = Vec::new();
    while if sequence.is_empty() {
        !data.is_empty()
    } else {
        types.peek().is_some()
    } {
        let ty = if sequence.is_empty() {
            take(&mut data, 1)?[0]
        } else {
            types.next().unwrap()
        };
        ensure!(ty.is_ascii_alphabetic(), "Invalid StarDict field type");
        let value = if !sequence.is_empty() && types.peek().is_none() {
            std::mem::take(&mut data)
        } else if ty.is_ascii_uppercase() {
            let len = u32be(&mut data)?;
            take(&mut data, len as usize)?
        } else {
            nul(&mut data)?
        };
        if ty.is_ascii_uppercase() {
            if ty == b'W'
                && (value.starts_with(b"RIFF")
                    || value.starts_with(b"RF64")
                    || value.starts_with(b"RIFX"))
            {
                html.push(crate::audio::control(&crate::audio::data_url(
                    "sound.wav",
                    value,
                )));
            }
            continue;
        }
        let text = std::str::from_utf8(value)?.trim_end_matches('\0');
        html.push(match ty {
            b'h' => text.to_owned(),
            b'r' => text
                .lines()
                .filter_map(|s| s.strip_prefix("snd:"))
                .filter_map(crate::audio::key)
                .map(|k| crate::audio::control(&format!("res/{k}")))
                .collect::<Vec<_>>()
                .join("<br>"),
            b'x' | b'g' => xdxf::fragment(text).unwrap_or_else(|_| plain(text)),
            _ => plain(text),
        });
    }
    ensure!(data.is_empty(), "Trailing StarDict fields");
    Ok(html.join("<br>"))
}

pub(super) fn open(path: &Path) -> Result<(String, Entries)> {
    let info = String::from_utf8(read_file(path)?)?;
    let mut lines = info.trim_start_matches('\u{feff}').lines();
    ensure!(
        lines.next() == Some("StarDict's dict ifo file"),
        "Invalid StarDict header"
    );
    let meta: HashMap<_, _> = lines.filter_map(|line| line.split_once('=')).collect();
    ensure!(
        matches!(meta.get("version"), Some(&"2.4.2" | &"3.0.0")),
        "Unsupported StarDict version"
    );
    let name = meta
        .get("bookname")
        .context("Missing StarDict bookname")?
        .to_string();
    let count: usize = meta
        .get("wordcount")
        .context("Missing wordcount")?
        .parse()?;
    let size: usize = meta
        .get("idxfilesize")
        .context("Missing idxfilesize")?
        .parse()?;
    let bits = meta.get("idxoffsetbits").copied().unwrap_or("32");
    ensure!(
        bits == "32" || (bits == "64" && meta["version"] == "3.0.0"),
        "Unsupported StarDict offset width"
    );
    let sequence = meta
        .get("sametypesequence")
        .copied()
        .unwrap_or("")
        .as_bytes();
    let index = companion(path, "idx", "idx.gz")?;
    ensure!(index.len() == size, "StarDict index size mismatch");
    let body = companion(path, "dict", "dict.dz")?;
    let mut input = index.as_slice();
    let mut entries = Entries::default();
    let mut records: Vec<Arc<str>> = Vec::new();
    while !input.is_empty() {
        let word = std::str::from_utf8(nul(&mut input)?)?;
        let offset = if bits == "32" {
            u32be(&mut input)? as u64
        } else {
            u64::from_be_bytes(take(&mut input, 8)?.try_into()?)
        };
        let start = usize::try_from(offset)?;
        let end = start
            .checked_add(u32be(&mut input)? as usize)
            .context("StarDict length overflow")?;
        let html: Arc<str> = fields(
            body.get(start..end)
                .context("StarDict entry outside data file")?,
            sequence,
        )?
        .into();
        entries.add(word, html.clone());
        records.push(html);
    }
    ensure!(records.len() == count, "StarDict wordcount mismatch");
    let syn = path.with_extension("syn");
    let mut synonyms = 0usize;
    if syn.exists() {
        let bytes = read_file(&syn)?;
        let mut input = bytes.as_slice();
        while !input.is_empty() {
            let word = std::str::from_utf8(nul(&mut input)?)?;
            let entry = records
                .get(u32be(&mut input)? as usize)
                .context("Invalid StarDict synonym target")?;
            entries.add(word, entry.clone());
            synonyms += 1;
        }
    }
    if let Some(expected) = meta.get("synwordcount") {
        ensure!(
            synonyms == expected.parse::<usize>()?,
            "StarDict synonym count mismatch"
        );
    }
    Ok((name, entries))
}

#[cfg(test)]
mod tests {
    use super::fields;

    #[test]
    fn mixed_records_keep_text_and_html_and_skip_binary_fields() {
        let record = b"mA & B\0W\0\0\0\x02\x01\xffh<i>x</i>\0";
        assert_eq!(fields(record, b"").unwrap(), "A &amp; B<br><i>x</i>");
        assert_eq!(
            fields(b"A & B\0<i>x</i>", b"mh").unwrap(),
            "A &amp; B<br><i>x</i>"
        );
        assert!(fields(b"W\0\0\0\x04\x01", b"").is_err());
    }
}
