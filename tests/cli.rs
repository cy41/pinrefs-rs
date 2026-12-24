use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const ROOT: &str = "图集 带空格";
const ID: &str = "e1_AfqPShy-Pin_0";
const SRC: &str = "https://i.pinimg.com/originals/de/ad/be/abc.png";
const PIN_URL: &str = "https://www.pinterest.com/pin/e1_AfqPShy-Pin_0/";
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
const CHANGED_PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mOo/w8AAgABf2x1vq4AAAAASUVORK5CYII=";

fn run(sandbox: &TempDir, args: &[&str], input: Option<&Value>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pinrefs"));
    cmd.args(args)
        .current_dir(sandbox.path())
        .env_clear()
        .env("HOME", sandbox.path())
        .env("PINREFS_HOME", sandbox.path().join("默认图库"))
        // 即使分支回归到联网，也把 HTTP 请求限制在本机回环地址。
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(input) = input {
        let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(input).unwrap())
            .unwrap();
        child.wait_with_output().unwrap()
    } else {
        cmd.stdin(Stdio::null()).output().unwrap()
    }
}

fn result(output: Output, code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout = {}\nstderr = {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    if matches!(code, 0 | 5) {
        assert!(
            output.stderr.is_empty(),
            "JSON results must be written to standard output"
        );
        serde_json::from_slice(&output.stdout).unwrap()
    } else {
        assert!(
            output.stdout.is_empty(),
            "JSON errors must be written to standard error"
        );
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert!(error["error"].as_str().is_some_and(|text| !text.is_empty()));
        error
    }
}

fn row(id: &str) -> Value {
    json!({
        "id": id,
        "pin_url": format!("https://www.pinterest.com/pin/{id}/"),
        "src": SRC,
        "width": 1,
        "height": 1,
        "title": "示例标题",
        "caption": "手写图注",
        "alt": "示例替代文本",
        "link": "https://example.org/demo",
        "pinner": "",
        "kind": "image"
    })
}

fn manifest(items: Vec<Value>) -> Value {
    json!({"schema": "pinrefs/1", "title": "旧版 图集", "source_url": "", "items": items})
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn cache(root: &Path, row: &mut Value) -> PathBuf {
    let bytes = STANDARD.decode(PNG).unwrap();
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let name = format!("images/{digest}.png");
    let file = root.join(&name);
    fs::create_dir_all(root.join("images")).unwrap();
    fs::write(&file, &bytes).unwrap();
    row["file"] = json!(name);
    row["bytes"] = json!(bytes.len());
    row["sha256"] = json!(digest);
    file
}

#[test]
fn help_includes_examples_for_every_command() {
    let sandbox = tempfile::tempdir().unwrap();
    let options: &[(&[&str], &str)] = &[
        (&["--help"], "pinrefs search"),
        (
            &["search", "--help"],
            "pinrefs search \"mobile onboarding\"",
        ),
        (&["save", "--help"], "pinrefs save hits.json --pick 2,5,8"),
        (&["list", "--help"], "pinrefs list ./refs"),
        (&["verify", "--help"], "pinrefs verify ./refs"),
        (&["resume", "--help"], "pinrefs resume ./refs"),
    ];
    for (args, example) in options {
        let output = run(&sandbox, args, None);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert!(String::from_utf8_lossy(&output.stdout).contains(example));
    }
}

#[test]
fn list_and_verify_only_read_the_archive() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    let mut item = row(ID);
    let image = cache(&root, &mut item);
    let meta = root.join("manifest.json");
    write_json(&meta, &manifest(vec![item.clone()]));
    let original = fs::read(&meta).unwrap();
    let gallery = root.join("index.html");
    fs::write(&gallery, "旧版图库页面").unwrap();

    let listed = result(run(&sandbox, &["list", ROOT, "--json"], None), 0);
    let checked = result(run(&sandbox, &["verify", ROOT, "--json"], None), 0);
    assert_eq!(listed["verified"], false);
    assert_eq!(checked["verified"], true);
    for status in [listed, checked] {
        assert_eq!(status["title"], "旧版 图集");
        assert_eq!(status["planned"], 1);
        assert_eq!(status["count"], 1);
        assert_eq!(status["unique_count"], 1);
        assert_eq!(status["invalid"], json!([]));
        assert_eq!(status["pending"], json!([]));
        for (field, expected) in [("path", &root), ("gallery", &gallery), ("manifest", &meta)] {
            assert_eq!(
                fs::canonicalize(status[field].as_str().unwrap()).unwrap(),
                fs::canonicalize(expected).unwrap()
            );
        }
        assert_eq!(status["items"], json!([item]));
    }
    let human = run(&sandbox, &["list", ROOT], None);
    assert!(human.status.success());
    let lines = String::from_utf8(human.stdout).unwrap();
    assert!(lines.contains("旧版 图集 · 1 item"));
    assert!(lines.contains("1 unique image"));
    assert!(lines.contains("手写图注"));
    assert!(lines.contains(PIN_URL));

    // 替换为尺寸、格式、字节数都一致的有效 PNG，确认校验比较实际哈希。
    let damaged = STANDARD.decode(CHANGED_PNG).unwrap();
    assert_eq!(damaged.len() as u64, item["bytes"].as_u64().unwrap());
    fs::write(&image, &damaged).unwrap();
    let listed = result(run(&sandbox, &["list", ROOT, "--json"], None), 0);
    assert_eq!(listed["count"], 1);
    let checked = result(run(&sandbox, &["verify", ROOT, "--json"], None), 5);
    assert_eq!(checked["count"], 0);
    assert_eq!(checked["invalid"], json!([1]));
    assert_eq!(checked["pending"], json!([]));
    let human = run(&sandbox, &["verify", ROOT], None);
    assert_eq!(human.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&human.stderr).contains("Invalid items [1]"));
    assert_eq!(fs::read(meta).unwrap(), original);
    assert_eq!(fs::read_to_string(gallery).unwrap(), "旧版图库页面");
    assert_eq!(fs::read(image).unwrap(), damaged);
    assert!(!root.join(".pinrefs.lock").exists());
}

#[test]
fn missing_digest_and_pending_rows_are_distinct() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    let mut old_item = row(ID);
    cache(&root, &mut old_item);
    old_item.as_object_mut().unwrap().remove("sha256");
    write_json(
        &root.join("manifest.json"),
        &manifest(vec![old_item, row("pending_2")]),
    );

    for subcommand in ["list", "verify"] {
        let status = result(run(&sandbox, &[subcommand, ROOT, "--json"], None), 5);
        assert_eq!(status["invalid"], json!([1]));
        assert_eq!(status["pending"], json!([2]));
        assert_eq!(status["planned"], 2);
        assert_eq!(status["count"], 0);
        assert_eq!(status["unique_count"], 0);
        assert!(status["gallery"].is_null());
    }
    assert!(!root.join("index.html").exists());
}

#[test]
fn resume_reuses_legacy_cache_and_regenerates_gallery() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    let mut saved = row(ID);
    saved["title"] = json!("<strong>示例</strong>");
    saved["caption"] = json!("");
    let image = cache(&root, &mut saved);
    let images = fs::read(&image).unwrap();
    let pending = row("duplicate_2");
    write_json(
        &root.join("manifest.json"),
        &manifest(vec![saved.clone(), pending]),
    );

    for _ in 0..2 {
        let resumed = result(run(&sandbox, &["resume", ROOT, "--json"], None), 0);
        assert_eq!(resumed["cached"], 2);
        assert_eq!(resumed["downloaded"], 0);
        assert_eq!(resumed["failed"], json!([]));
        assert_eq!(resumed["count"], 2);
        assert_eq!(resumed["unique_count"], 1);
        assert_eq!(resumed["items"][0], saved);
        assert_eq!(resumed["items"][1]["id"], "duplicate_2");
        assert_eq!(resumed["items"][1]["file"], saved["file"]);
        assert_eq!(resumed["items"][1]["sha256"], saved["sha256"]);
    }
    assert_eq!(fs::read_dir(root.join("images")).unwrap().count(), 1);
    assert_eq!(fs::read(image).unwrap(), images);
    let html = fs::read_to_string(root.join("index.html")).unwrap();
    assert!(html.contains(PIN_URL));
    assert!(!html.contains("<strong>示例</strong>"));
    result(run(&sandbox, &["verify", ROOT, "--json"], None), 0);
}

#[test]
fn save_imports_upstream_json_from_stdin_in_pick_order() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    let mut first = row(ID);
    let mut cover = row("991234567890123456");
    cover["kind"] = json!("video_cover");
    cache(&root, &mut first);
    cache(&root, &mut cover);
    write_json(&root.join("manifest.json"), &manifest(vec![first, cover]));

    let mut upstream_cover = row("unused");
    upstream_cover["id"] = json!(991_234_567_890_123_456_u64);
    for key in ["width", "height", "kind", "pin_url"] {
        upstream_cover.as_object_mut().unwrap().remove(key);
    }
    upstream_cover["resolution"] = json!({"x": 1, "y": 1});
    upstream_cover["media_stream"] = json!({"video": {}});
    let upstream = json!({"results": [{
        "input": "模拟来源",
        "items": [upstream_cover, row(ID), row("unselected")]
    }]});
    let saved = result(
        run(
            &sandbox,
            &[
                "save",
                "-",
                "--pick",
                "2,1",
                "--title",
                "旧版  图集",
                "-o",
                ROOT,
                "--json",
            ],
            Some(&upstream),
        ),
        0,
    );
    assert_eq!(saved["title"], "旧版 图集");
    assert_eq!(saved["downloaded"], 0);
    assert_eq!(saved["cached"], 2);
    assert_eq!(saved["items"][0]["id"], ID);
    assert_eq!(saved["items"][1]["id"], "991234567890123456");
    assert_eq!(saved["items"][1]["kind"], "video_cover");
    assert_eq!(saved["items"][1]["link"], "https://example.org/demo");
    assert_eq!(
        fs::canonicalize(saved["path"].as_str().unwrap()).unwrap(),
        fs::canonicalize(root).unwrap()
    );
}

#[test]
fn bad_arguments_and_untrusted_sources_return_json_errors() {
    let sandbox = tempfile::tempdir().unwrap();
    for args in [
        &["search", "demo", "-n", "0", "--json"][..],
        &["search", "demo", "-n", "51", "--json"],
        &["search", "demo", "--min-side", "0", "--json"],
        &["search", "demo", "--media", "unknown", "--json"],
        &["search", "demo", "-o", ROOT, "--json"],
        &[
            "search",
            "https://notpinterest.com/search/pins/?q=bad",
            "--json",
        ],
        &[
            "search",
            "https://www.pinterest.com/pin/nested/extra/",
            "--json",
        ],
        &[
            "search",
            "https://www.pinterest.com/search/pins/?q=",
            "--json",
        ],
        &["search", "demo", "--unknown-option", "--json"],
    ] {
        result(run(&sandbox, args, None), 2);
    }
    let input = "预览数据.json";
    let input_file = sandbox.path().join(input);
    write_json(&input_file, &manifest(vec![row(ID)]));
    for pick in ["0", "1,1", "a", "2"] {
        result(
            run(&sandbox, &["save", input, "--pick", pick, "--json"], None),
            2,
        );
    }
    for url in [
        "https://i.pinimg.com.example.org/originals/a.png",
        "https://i.pinimg.com/736x/a.png",
        "https://i.pinimg.com/originals/a.png?track=1",
        "file:///a.png",
        "http://i.pinimg.com/originals/a.png",
    ] {
        let mut item = row(ID);
        item["src"] = json!(url);
        write_json(&input_file, &manifest(vec![item]));
        result(run(&sandbox, &["save", input, "--json"], None), 2);
    }
    assert!(!sandbox.path().join(ROOT).exists());
    assert!(!sandbox.path().join("默认图库").exists());
}

#[test]
fn conflicts_and_io_errors_preserve_existing_data() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    fs::create_dir(&root).unwrap();
    result(run(&sandbox, &["list", ROOT, "--json"], None), 2);
    result(run(&sandbox, &["resume", ROOT, "--json"], None), 2);

    let input = "预览数据.json";
    write_json(
        &sandbox.path().join(input),
        &manifest(vec![row("new_selection")]),
    );
    let notes = root.join("notes.txt");
    fs::write(&notes, "原有笔记").unwrap();
    let save = ["save", input, "-o", ROOT, "--json"];
    result(run(&sandbox, &save, None), 2);
    assert_eq!(fs::read_to_string(&notes).unwrap(), "原有笔记");
    assert!(!root.join("images").exists());

    let mut saved = row(ID);
    cache(&root, &mut saved);
    let meta = root.join("manifest.json");
    write_json(&meta, &manifest(vec![saved]));
    let original = fs::read(&meta).unwrap();
    result(run(&sandbox, &save, None), 2);
    assert_eq!(fs::read(meta).unwrap(), original);
    assert!(!root.join("index.html").exists());

    let blocked = format!("{ROOT}/notes.txt/child");
    result(
        run(&sandbox, &["save", input, "-o", &blocked, "--json"], None),
        4,
    );
    assert_eq!(fs::read_to_string(notes).unwrap(), "原有笔记");
}

#[cfg(unix)]
#[test]
fn verify_and_resume_reject_a_symlinked_image_directory() {
    let sandbox = tempfile::tempdir().unwrap();
    let root = sandbox.path().join(ROOT);
    let mut saved = row(ID);
    let image = cache(&root, &mut saved);
    let meta = root.join("manifest.json");
    write_json(&meta, &manifest(vec![saved]));
    let outside = sandbox.path().join("图集外部");
    fs::rename(root.join("images"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("images")).unwrap();

    let checked = result(run(&sandbox, &["verify", ROOT, "--json"], None), 5);
    assert_eq!(checked["invalid"], json!([1]));
    result(run(&sandbox, &["resume", ROOT, "--json"], None), 2);
    assert_eq!(
        fs::read(outside.join(image.file_name().unwrap())).unwrap(),
        STANDARD.decode(PNG).unwrap()
    );
    assert!(!root.join("index.html").exists());
}
