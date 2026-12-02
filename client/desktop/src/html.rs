//! HTML helpers of the zebkit pages, free of the engine (tested on every system).

use std::path::Path;

/// `html` with `<base href="{href}">` first in its head, where it wins over
/// any other `<base>` (the first with an `href` is the document's).
pub fn with_base(html: &str, href: &str) -> String {
    let tag = format!(r#"<base href="{}">"#, escape(href));
    let lower = html.to_ascii_lowercase();
    let after = |open: &str| -> Option<usize> {
        let start = lower.find(open)?;
        // `<head>` or `<head ...>`, not `<header>`.
        let next = lower[start + open.len()..].chars().next()?;
        if next != '>' && !next.is_ascii_whitespace() {
            return None;
        }
        Some(start + lower[start..].find('>')? + 1)
    };
    let at = after("<head")
        .or_else(|| after("<html"))
        .or_else(|| after("<!doctype"))
        .unwrap_or(0);
    let mut out = String::with_capacity(html.len() + tag.len());
    out.push_str(&html[..at]);
    out.push_str(&tag);
    out.push_str(&html[at..]);
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn content_type(file: &Path) -> &'static str {
    let ext = file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::with_base;

    #[test]
    fn the_base_goes_first_in_the_head() {
        let html = r#"<!doctype html><html><head><meta charset="utf-8"><base href="file:///x/"></head></html>"#;
        let out = with_base(html, "wikit-page://local/fs/x/");
        assert!(
            out.starts_with(
                r#"<!doctype html><html><head><base href="wikit-page://local/fs/x/"><meta"#
            ),
            "{out}"
        );
        assert_eq!(
            with_base("<header>x</header>", "a"),
            r#"<base href="a"><header>x</header>"#
        );
        assert_eq!(
            with_base("<h1>Preview</h1>", "a&b"),
            r#"<base href="a&amp;b"><h1>Preview</h1>"#
        );
    }
}
