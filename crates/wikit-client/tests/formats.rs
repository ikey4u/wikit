use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::tempdir;
use wikit_base::{LocalDictionary, mdict::create_mdx};
use wikit_client::{Snapshot, dispatch};

fn call(root: &Path, request: Value) -> Value {
    serde_json::from_str(&dispatch(root, &request.to_string()).unwrap()).unwrap()
}
fn library(root: &Path) {
    fs::write(root.join("client.json"), "{}").unwrap();
}
fn stardict(dir: &Path) -> Vec<PathBuf> {
    let primary = dir.join("sample.ifo");
    let index = primary.with_extension("idx");
    let data = primary.with_extension("dict");
    let syn = primary.with_extension("syn");
    fs::write(&primary, "StarDict's dict ifo file\nversion=3.0.0\nbookname=Star\nwordcount=1\nsynwordcount=1\nidxoffsetbits=64\nidxfilesize=16\nsametypesequence=h\n").unwrap();
    let html = b"<b>star definition</b>";
    let mut record = b"cat\0".to_vec();
    record.extend(0u64.to_be_bytes());
    record.extend((html.len() as u32).to_be_bytes());
    fs::write(&index, record).unwrap();
    fs::write(&data, html).unwrap();
    fs::write(&syn, b"kitty\0\0\0\0\0").unwrap();
    vec![data, syn, primary, index]
}

#[test]
fn import_select_and_look_up_all_five_after_original_files_are_removed() {
    let root = tempdir().unwrap();
    library(root.path());
    let originals = tempdir().unwrap();
    let dir = originals.path();
    let text = dir.join("sample.txt");
    fs::write(&text, "cat\nshared definition\n</>\n").unwrap();
    let wikit = LocalDictionary::create(&text, Some(dir.join("sample.wikit"))).unwrap();
    fs::write(
        &text,
        "cat\nshared definition\n</>\nkitten\n@@@LINK=cat\n</>\n",
    )
    .unwrap();
    let mdx = dir.join("sample.mdx");
    create_mdx("MDX", "", "", &text, &mdx).unwrap();
    let star = stardict(dir);
    let dictd = dir.join("other.index");
    fs::write(&dictd, "cat\tC\tE\n").unwrap();
    fs::write(dictd.with_extension("dict"), b"__<&OK").unwrap();
    let xdxf = dir.join("visual.xdxf");
    fs::write(&xdxf, r#"<xdxf lang_from="ENG" lang_to="ZHO"><full_name>XML</full_name><ar><k>cat<opt>s</opt></k><def><b>XML &amp; text</b></def></ar></xdxf>"#).unwrap();
    let requests = [
        (
            json!({"action":"import","source":wikit}),
            "cat",
            "shared definition",
        ),
        (
            json!({"action":"import","source":mdx}),
            "KITTEN",
            "shared definition",
        ),
        (
            json!({"action":"importFiles","paths":star}),
            "kitty",
            "<b>star definition</b>",
        ),
        (
            json!({"action":"import","source":dictd}),
            "cat",
            "&lt;&amp;OK",
        ),
        (
            json!({"action":"importFiles","paths":[xdxf]}),
            "cats",
            "<strong>XML &amp; text</strong>",
        ),
    ];
    let mut expected = Vec::new();
    for (request, word, html) in requests {
        let snapshot: Snapshot = serde_json::from_value(call(root.path(), request)).unwrap();
        assert!(snapshot.errors.is_empty());
        expected.push((snapshot.dictionaries.last().unwrap().id.clone(), word, html));
    }
    drop(originals);
    for (id, word, html) in expected {
        call(root.path(), json!({"action":"select","dictionary":id}));
        let result = call(
            root.path(),
            json!({"action":"lookup","dictionary":id,"word":word}),
        );
        assert!(result["html"].as_str().unwrap().contains(html), "{result}");
        assert_eq!(result["count"], 1);
        let details = call(
            root.path(),
            json!({"action":"dictionaryDetails","dictionary":id}),
        );
        if word == "cats" {
            assert_eq!(details["language"], "ENG → ZHO");
        } else {
            assert!(details["language"].is_null(), "{details}");
        }
    }
}

#[test]
fn incomplete_and_corrupt_import_leave_library_untouched() {
    let root = tempdir().unwrap();
    library(root.path());
    let originals = tempdir().unwrap();
    let files = stardict(originals.path());
    let primary = &files[2];
    for request in [
        json!({"action":"importFiles","paths":[primary]}),
        json!({"action":"importFiles","paths":[primary,primary]}),
    ] {
        assert!(dispatch(root.path(), &request.to_string()).is_err());
    }
    fs::write(&files[3], [0xff; 16]).unwrap();
    assert!(
        dispatch(
            root.path(),
            &json!({"action":"import","source":primary}).to_string()
        )
        .is_err()
    );
    assert_eq!(
        call(root.path(), json!({"action":"snapshot"}))["dictionaries"],
        json!([])
    );
    assert_eq!(
        fs::read_dir(root.path().join("dictionaries"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn independent_mdx_utf16_lzo_and_encrypted_index() {
    // Generated with zhansliu/writemdict 2.0 format, UTF-16, LZO, encrypt_index=True.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unicode.mdx");
    let book = wikit_base::Dictionary::open(path).unwrap();
    for query in ["中文", "alias"] {
        assert_eq!(book.lookup(query).unwrap()[0].1, "<b>文字</b>");
    }
}

#[test]
fn pronunciation_survives_multi_file_import_and_removal_of_originals() {
    let root = tempdir().unwrap();
    library(root.path());
    let original = tempdir().unwrap();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio");
    let mut paths = Vec::new();
    for name in ["Voices.mdx", "Voices.mdd", "voices/Hello UK.wav"] {
        // Mobile providers commonly return only display names of selected files.
        let target = original.path().join(Path::new(name).file_name().unwrap());
        fs::copy(assets.join(name), &target).unwrap();
        paths.push(target);
    }
    let catalog = call(root.path(), json!({"action":"importFiles","paths":paths}));
    drop(original);
    let result = call(
        root.path(),
        json!({"action":"lookup","dictionary":catalog["dictionaries"][0]["id"],"word":"hello"}),
    );
    let html = result["html"].as_str().unwrap();
    assert!(html.contains("data:audio/mpeg;base64,SUQz"));
    assert!(html.contains("data:audio/wav;base64,UklGR"));
    assert_eq!(html.matches("data-wikit-audio=\"\"").count(), 2);
    assert!(!html.contains("sound://"));
}
