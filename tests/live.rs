//! 仅显式执行。公网行为和排序可能变化，默认 CI 不请求 Pinterest。
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run(cwd: &Path, args: &[&str], code: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_pinrefs"))
        .args(args)
        .arg("--json")
        .current_dir(cwd)
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(code),
        "Unexpected exit code for {}\nstderr = {}\nstdout = {}",
        args[0],
        String::from_utf8_lossy(&result.stderr),
        String::from_utf8_lossy(&result.stdout)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
#[ignore = "Requires internet access to check public Pinterest sources and repair"]
fn public_sources_and_repair() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let preview = run(root, &["search", "iphone app design 引导", "-n", "3"], 0);
    assert_eq!(preview["count"], 3);
    assert!(!root.join("images").exists());
    fs::write(
        root.join("items.json"),
        serde_json::to_vec(&preview).unwrap(),
    )
    .unwrap();
    let result = run(
        root,
        &["save", "items.json", "--pick", "2,1", "-o", "saved"],
        0,
    );
    assert_eq!(result["items"][0]["id"], preview["items"][1]["id"]);
    assert_eq!(result["count"], 2);
    let cached = run(root, &["resume", "saved"], 0);
    assert_eq!(cached["cached"], 2);
    assert_eq!(cached["downloaded"], 0);
    let file = root
        .join("saved")
        .join(result["items"][0]["file"].as_str().unwrap());
    let original = fs::read(&file).unwrap();
    fs::write(&file, b"truncated").unwrap();
    let invalid = run(root, &["verify", "saved"], 5);
    assert_eq!(invalid["invalid"][0], 1);
    let repaired = run(root, &["resume", "saved"], 0);
    assert_eq!(repaired["downloaded"], 1);
    assert_eq!(fs::read(file).unwrap(), original);
    let pin = run(
        root,
        &[
            "search",
            "https://www.pinterest.com/pin/177962622755068364/",
        ],
        0,
    );
    assert_eq!(pin["count"], 1);
    assert_eq!(pin["items"][0]["id"], "177962622755068364");
    let board = run(
        root,
        &[
            "search",
            "https://www.pinterest.com/panora_watch/uiux/",
            "-n",
            "1",
        ],
        0,
    );
    assert_eq!(board["count"], 1);
}
