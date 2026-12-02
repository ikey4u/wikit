//! What zebkit views load: dictionary HTML and the local files it
//! refers to, served from the `wikit-page:` scheme.
//!
//! A dictionary's HTML comes as a string with a base URL (`baseUrl`: its
//! directory as `file://`, or a dictionary server's `http(s)://` media root).
//! A page of `wikit-page://local/` cannot read `file://`, so a local base is
//! served from the same origin under `/fs/<absolute path>`, limited to the
//! directories the app has shown pages from. Remote bases stay as they are.
//! The scheme is not marked secure, so `http://` media of dictionary servers
//! are not blocked as mixed content.

use crate::html::{content_type, with_base};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use url::Url;
use zebkit::scheme::{self, Request};

pub const SCHEME: &str = "wikit-page";
const ORIGIN: &str = "wikit-page://local";

thread_local! {
    /// The HTML of each component, by its id (the engine's thread only).
    static PAGES: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
    /// The directories pages may read files from (canonical).
    static ROOTS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Makes the scheme the engine's, before it starts.
pub fn register() -> bool {
    scheme::register(SCHEME, scheme::STANDARD | scheme::FETCH)
}

/// Answers the scheme's requests, once the engine has started.
pub fn serve() {
    scheme::handle(SCHEME, answer);
}

/// Keeps `html` for component `id`, its base made servable, and returns the URL
/// to load (`seq` makes each change a new navigation).
pub fn publish(id: u64, seq: u64, html: &str, base_url: &str) -> String {
    let base = servable_base(base_url);
    let html = match &base {
        Some(base) => with_base(html, base),
        None => html.to_owned(),
    };
    PAGES.with(|pages| pages.borrow_mut().insert(id, html));
    format!("{ORIGIN}/~page/{id}/{seq}")
}

/// Forgets component `id`'s page.
pub fn forget(id: u64) {
    PAGES.with(|pages| pages.borrow_mut().remove(&id));
}

/// `base_url` as a page of the scheme can use it: a local directory under
/// `/fs/`, now allowed; `http(s)` as it is; anything else, none.
fn servable_base(base_url: &str) -> Option<String> {
    let url = Url::parse(base_url).ok()?;
    match url.scheme() {
        "file" => {
            let dir = url.to_file_path().ok()?.canonicalize().ok()?;
            let path = Url::from_directory_path(&dir).ok()?.path().to_owned();
            ROOTS.with(|roots| {
                let mut roots = roots.borrow_mut();
                if !roots.contains(&dir) {
                    roots.push(dir);
                }
            });
            Some(format!("{ORIGIN}/fs{path}"))
        }
        "http" | "https" => Some(url.to_string()),
        _ => None,
    }
}

fn answer(request: Request) {
    let Some(url) = Url::parse(&request.url())
        .ok()
        .filter(|u| u.host_str() == Some("local"))
    else {
        return request.respond(404, "", b"");
    };
    let path = url.path();
    if let Some(rest) = path.strip_prefix("/~page/") {
        let id = rest.split('/').next().and_then(|id| id.parse::<u64>().ok());
        let html = id.and_then(|id| PAGES.with(|pages| pages.borrow().get(&id).cloned()));
        return match html {
            Some(html) => request.respond(
                200,
                "Content-Type: text/html; charset=utf-8",
                html.as_bytes(),
            ),
            None => request.respond(404, "", b""),
        };
    }
    if let Some(rest) = path.strip_prefix("/fs") {
        if let Some(file) = allowed_file(rest) {
            let headers = format!("Content-Type: {}", content_type(&file));
            return request.respond_file(&file, &headers);
        }
    }
    request.respond(404, "", b"");
}

/// The file at `path` (an absolute URL path, percent-encoded), if it is inside
/// a directory pages may read.
fn allowed_file(path: &str) -> Option<PathBuf> {
    let file = Url::parse(&format!("file://{path}"))
        .ok()?
        .to_file_path()
        .ok()?;
    let file = file.canonicalize().ok()?;
    let inside = ROOTS.with(|roots| roots.borrow().iter().any(|root| file.starts_with(root)));
    (inside && file.is_file()).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_resources_use_an_encoded_base_and_stay_inside_the_dictionary() {
        let root = tempfile::tempdir().unwrap();
        let dictionary = root.path().join("词典 assets");
        std::fs::create_dir(&dictionary).unwrap();
        let css = dictionary.join("main.css");
        std::fs::write(&css, "body { color: blue }").unwrap();
        let outside = root.path().join("private.txt");
        std::fs::write(&outside, "outside").unwrap();
        ROOTS.with(|roots| roots.borrow_mut().clear());
        let base = Url::from_directory_path(&dictionary).unwrap().to_string();
        let url = publish(99, 1, "<html><head></head><body>Word</body></html>", &base);
        assert_eq!(url, "wikit-page://local/~page/99/1");
        PAGES.with(|pages| {
            assert!(pages.borrow()[&99].contains("<base href=\"wikit-page://local/fs/"))
        });
        assert_eq!(
            allowed_file(Url::from_file_path(&css).unwrap().path()),
            Some(css.canonicalize().unwrap())
        );
        assert!(allowed_file(Url::from_file_path(&outside).unwrap().path()).is_none());
        #[cfg(unix)]
        {
            let link = dictionary.join("escape.txt");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(allowed_file(Url::from_file_path(&link).unwrap().path()).is_none());
        }
        forget(99);
        ROOTS.with(|roots| roots.borrow_mut().clear());
    }

    #[test]
    fn remote_resource_bases_preserve_prefixes_and_unsupported_schemes_are_rejected() {
        assert_eq!(
            servable_base("https://example.org/prefix/assets/"),
            Some("https://example.org/prefix/assets/".into())
        );
        assert_eq!(servable_base("javascript:alert(1)"), None);
        assert_eq!(servable_base(""), None);
    }
}
