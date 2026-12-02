use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn dictionary_endpoints_and_assets() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.txt");
    std::fs::write(
        &source,
        "hello\n<p>Hello world</p>\n</>\n你好\n<p>中文释义</p>\n</>\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("sample.toml"),
        "name = 'Sample'\ncss = ['a.css', 'b.css']\njs = 'a.js, b.js'\n",
    )
    .unwrap();
    for (name, content) in [
        ("a.css", "p{color:red}"),
        ("b.css", "p{color:blue}"),
        ("a.js", "var x=1"),
        ("b.js", "x=2"),
        ("secret.toml", "secret"),
    ] {
        std::fs::write(dir.path().join(name), content).unwrap();
    }
    let path = wikit_base::LocalDictionary::create(&source, None::<&std::path::Path>).unwrap();
    let catalog = wikit_server::Catalog::load(&[path.clone()]).unwrap();
    let app = wikit_server::router(catalog);
    let id = wikit_base::crypto::md5(path.canonicalize().unwrap().to_string_lossy().as_bytes());
    // Direct query works before /list is ever called.
    let query = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/wikit/query?dictname={id}&word=hello"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(query.status(), StatusCode::OK);
    let body = query.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<(String, String)> = serde_json::from_slice(&body).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, "hello");
    for (uri, status, contains) in [
        ("/wikit/list".into(), 200, "Sample"),
        (format!("/wikit/style?dictname={id}"), 200, "color:blue"),
        (format!("/wikit/script?dictname={id}"), 200, ";"),
        (format!("/wikit/base?dictname={id}"), 200, "wikit/assets/"),
        (
            format!("/wikit/query?dictname={id}&word=%E4%BD%A0%E5%A5%BD"),
            200,
            "中文释义",
        ),
        (
            format!("/wikit/query?dictname={id}&word=zzzzzzzzzz"),
            200,
            "[]",
        ),
        (
            "/wikit/query?dictname=absent&word=hello".into(),
            404,
            "Unknown",
        ),
        (
            format!("/wikit/query?dictname={id}&word="),
            400,
            "Enter a word",
        ),
        (format!("/wikit/assets/{id}/a.css"), 200, "color:red"),
        (
            format!("/wikit/assets/{id}/secret.toml"),
            404,
            "Asset not found",
        ),
        (
            format!("/wikit/assets/{id}/%2e%2e/Cargo.toml"),
            404,
            "Asset not found",
        ),
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains(contains));
    }
}

#[tokio::test]
async fn local_and_online_names_can_match_without_mixing_definitions() {
    use wikit_client::{Client, Definition, Request, Snapshot};

    let dir = tempfile::tempdir().unwrap();
    let make_book = |file: &str, meaning: &str| {
        let path = dir.path().join(file).with_extension("txt");
        std::fs::write(&path, format!("hello\n{meaning}\n</>\n")).unwrap();
        std::fs::write(path.with_extension("toml"), "name = 'Everyday words'").unwrap();
        wikit_base::LocalDictionary::create(&path, Some(path.with_extension("wikit"))).unwrap()
    };
    let local = make_book("local", "Definition from the device");
    let remote = make_book("remote", "Definition from the server");
    let catalog = wikit_server::Catalog::load(&[remote]).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, wikit_server::router(catalog))
            .await
            .unwrap();
    });
    let root = dir.path().join("client");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("client.json"), r#"{"sources":[]}"#).unwrap();
    let (client, local_id) = tokio::task::spawn_blocking(move || {
        let client = Client::new(root);
        let _: Snapshot = client
            .request(Request::Import {
                source: local.display().to_string(),
            })
            .unwrap();
        let sources: Snapshot = client
            .request(Request::AddSource {
                source: format!("http://reader:test-password@{address}"),
            })
            .unwrap();
        let [local, online] = sources.dictionaries.as_slice() else {
            panic!("expected both sources")
        };
        assert_eq!(local.name, online.name);
        assert_ne!(local.id, online.id);
        assert_eq!(local.server, None);
        assert_eq!(online.server.as_deref(), Some(address.to_string().as_str()));
        assert!(
            !serde_json::to_string(&sources)
                .unwrap()
                .contains("test-password")
        );
        for (book, expected) in [(local, "from the device"), (online, "from the server")] {
            let _: serde_json::Value = client
                .request(Request::Select {
                    dictionary: book.id.clone(),
                })
                .unwrap();
            let entry: Definition = client
                .request(Request::Lookup {
                    dictionary: book.id.clone(),
                    word: "hello".into(),
                })
                .unwrap();
            assert_eq!(entry.dictionary, book.id);
            assert!(entry.html.contains(expected));
        }
        let restored: Snapshot = client.request(Request::Snapshot).unwrap();
        assert_eq!(restored.selected, online.id);
        (client, local.id.clone())
    })
    .await
    .unwrap();
    server.abort();
    let _ = server.await;
    tokio::task::spawn_blocking(move || {
        let offline: Snapshot = client.request(Request::Snapshot).unwrap();
        assert_eq!(offline.dictionaries.len(), 1);
        assert!(!offline.errors.is_empty());
        let entry: Definition = client
            .request(Request::Lookup {
                dictionary: local_id,
                word: "hello".into(),
            })
            .unwrap();
        assert!(entry.html.contains("from the device"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn download_multipart_dictionary_then_lookup_offline() {
    use axum::{Router, routing::get};
    use wikit_client::{Client, Definition, Request, Snapshot};
    let files = Router::new()
        .route("/books/A%20B.index", get(|| async { "cat\tA\tD\n" }))
        .route("/books/A%20B.dict", get(|| async { "猫" }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, files).await.unwrap() });
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("client.json"), "{}").unwrap();
    let client = Client::new(root.path().to_owned());
    let downloaded = client.clone();
    let id = tokio::task::spawn_blocking(move || {
        let catalog: Snapshot = downloaded
            .request(Request::Import {
                source: format!("http://{address}/books/A%20B.index"),
            })
            .unwrap();
        assert!(catalog.errors.is_empty());
        assert!(catalog.dictionaries[0].server.is_none());
        catalog.dictionaries[0].id.clone()
    })
    .await
    .unwrap();
    task.abort();
    let _ = task.await;
    tokio::task::spawn_blocking(move || {
        let definition: Definition = client
            .request(Request::Lookup {
                dictionary: id,
                word: "cat".into(),
            })
            .unwrap();
        assert_eq!(definition.count, 1);
        assert!(definition.html.contains("猫"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn pronunciation_endpoint_serves_mdd_and_external_file_ranges() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/wikit-client/tests/fixtures/audio/Voices.mdx")
        .canonicalize()
        .unwrap();
    let id = wikit_base::crypto::md5(source.to_string_lossy().as_bytes());
    let app = wikit_server::router(wikit_server::Catalog::load(&[source]).unwrap());
    for (path, mime, magic) in [
        ("En%20US/HELLO.mp3", "audio/mpeg", b"ID3".as_slice()),
        ("voices/Hello%20UK.wav", "audio/wav", b"RIF".as_slice()),
    ] {
        let uri = format!("/wikit/assets/{id}/{path}");
        let reply = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header("Range", "bytes=0-2")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reply.status(), 206);
        assert_eq!(reply.headers()["Content-Type"], mime);
        assert!(
            reply.headers()["Content-Range"]
                .to_str()
                .unwrap()
                .starts_with("bytes 0-2/")
        );
        assert_eq!(
            &reply.into_body().collect().await.unwrap().to_bytes()[..],
            magic
        );
    }
}

#[tokio::test]
async fn download_audio_dictionary_and_use_without_server() {
    use wikit_client::{Client, Definition, Request, Snapshot};
    let files = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/wikit-client/tests/fixtures/audio");
    let service =
        wikit_server::router(wikit_server::Catalog::load(&[files.join("Voices.mdx")]).unwrap())
            .nest_service("/downloads", tower_http::services::ServeDir::new(files));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(socket, service).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("client.json"), "{}").unwrap();
    let client = Client::new(dir.path().to_owned());
    let reader = client.clone();
    let local = tokio::task::spawn_blocking(move || {
        let live: Snapshot = reader
            .request(Request::AddSource {
                source: format!("http://{address}"),
            })
            .unwrap();
        let rendered: Definition = reader
            .request_for_custom_origin(Request::Lookup {
                dictionary: live.dictionaries[0].id.clone(),
                word: "hello".into(),
            })
            .unwrap();
        assert!(rendered.html.contains("data:audio/mpeg;base64,SUQz"));
        let imported: Snapshot = reader
            .request(Request::Import {
                source: format!("http://{address}/downloads/Voices.mdx"),
            })
            .unwrap();
        imported
            .dictionaries
            .into_iter()
            .find(|book| book.server.is_none())
            .unwrap()
            .id
    })
    .await
    .unwrap();
    task.abort();
    let _ = task.await;
    tokio::task::spawn_blocking(move || {
        let offline: Definition = client
            .request(Request::Lookup {
                dictionary: local,
                word: "hello".into(),
            })
            .unwrap();
        assert!(offline.html.contains("data:audio/mpeg;base64,SUQz"));
        assert!(offline.html.contains("data:audio/wav;base64,UklGR"));
    })
    .await
    .unwrap();
}
