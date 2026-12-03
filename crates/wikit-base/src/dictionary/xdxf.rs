//! Logical and visual XDXF articles. Map known markup to HTML and retain unknown elements' text.
use super::{Entries, escape, read_file};
use anyhow::{Context, Result, ensure};
use roxmltree::{Document, Node, ParsingOptions};
use std::{path::Path, sync::Arc};

fn render(node: Node<'_, '_>, html: &mut String, in_article: bool, depth: usize) -> Result<()> {
    ensure!(depth < 128, "XDXF markup nesting too deep");
    if node.is_text() {
        html.push_str(&escape(node.text().unwrap_or_default()));
        return Ok(());
    }
    let tag = node.tag_name().name();
    if in_article && tag == "k" {
        return Ok(());
    }
    if tag == "rref"
        && node
            .attribute("type")
            .is_none_or(|t| matches!(t, "sound" | "audio" | "snd"))
    {
        if let Some(key) = node.text().and_then(crate::audio::key) {
            html.push_str(&crate::audio::control(&key));
            return Ok(());
        }
    }
    if tag == "br" {
        html.push_str("<br>");
        return Ok(());
    }
    let mapped = match tag {
        "b" | "strong" => "strong",
        "i" | "em" | "pos" | "abr" | "abbr" => "em",
        "sup" => "sup",
        "sub" => "sub",
        "u" => "u",
        "def" | "deftext" | "dtrn" | "ex_orig" | "ex_tran" => "div",
        "ex" => "blockquote",
        "tr" => "span",
        _ => "",
    };
    if !mapped.is_empty() {
        html.push('<');
        html.push_str(mapped);
        html.push('>');
    }
    for child in node.children() {
        render(child, html, in_article, depth + 1)?;
    }
    if !mapped.is_empty() {
        html.push_str("</");
        html.push_str(mapped);
        html.push('>');
    }
    Ok(())
}
pub(super) fn fragment(text: &str) -> Result<String> {
    let xml = format!("<fragment>{text}</fragment>");
    let doc = Document::parse(&xml)?;
    let mut html = String::new();
    render(doc.root_element(), &mut html, false, 0)?;
    Ok(html)
}
fn keys(node: Node<'_, '_>) -> Result<Vec<String>> {
    let mut words = vec![String::new()];
    for child in node.children() {
        if child.has_tag_name("nu") {
            continue;
        }
        let segment: String = child
            .descendants()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect();
        if child.has_tag_name("opt") {
            ensure!(words.len() <= 128, "Too many optional XDXF key variants");
            let with: Vec<_> = words.iter().map(|s| format!("{s}{segment}")).collect();
            words.extend(with);
        } else {
            for word in &mut words {
                word.push_str(&segment);
            }
        }
    }
    Ok(words)
}
pub(super) struct Opened {
    pub name: String,
    pub entries: Entries,
    pub language: Option<String>,
}

pub(super) fn open(path: &Path) -> Result<Opened> {
    let raw = String::from_utf8(read_file(path)?)?;
    let doc = Document::parse_with_options(
        raw.trim_start_matches('\u{feff}'),
        ParsingOptions {
            allow_dtd: true,
            nodes_limit: 8_000_000,
            ..Default::default()
        },
    )?;
    let root = doc.root_element();
    ensure!(root.has_tag_name("xdxf"), "Invalid XDXF document");
    let language = root
        .attribute("lang_from")
        .zip(root.attribute("lang_to"))
        .map(|(from, to)| (from.trim(), to.trim()))
        .filter(|(from, to)| !from.is_empty() && !to.is_empty())
        .map(|(from, to)| format!("{from} → {to}"));
    let name = root
        .descendants()
        .find(|n| n.has_tag_name("full_title") || n.has_tag_name("full_name"))
        .or_else(|| {
            root.children()
                .find(|n| n.has_tag_name("meta_info"))?
                .children()
                .find(|n| n.has_tag_name("title"))
        })
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .trim_end_matches(".dz")
                .trim_end_matches(".xdxf")
                .to_owned()
        });
    let mut entries = Entries::default();
    for ar in root.descendants().filter(|n| n.has_tag_name("ar")) {
        let mut html = String::new();
        render(ar, &mut html, true, 0)?;
        let html: Arc<str> = html.into();
        for key in ar.children().filter(|n| n.has_tag_name("k")) {
            for word in keys(key)? {
                entries.add(&word, html.clone());
            }
        }
    }
    entries
        .0
        .first_key_value()
        .context("XDXF contains no indexed articles")?;
    Ok(Opened {
        name,
        entries,
        language,
    })
}
