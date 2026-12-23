use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const NAME: &str = "pinterest-research";
const MARKER: &str = ".pinrefs-skill.json";
const DOC: &[u8] = include_bytes!("../skills/pinterest-research/SKILL.md");
const AGENT: &[u8] = include_bytes!("../skills/pinterest-research/agents/openai.yaml");

struct Sandbox {
    _temp: tempfile::TempDir,
    project: PathBuf,
    home: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        // macOS 的临时目录可能经由 /var 符号链接。用真实路径测试正常安装。
        let root = temp.path().canonicalize().unwrap();
        let project = root.join("项目 with spaces");
        let home = root.join("用户 Home");
        fs::create_dir(&project).unwrap();
        fs::create_dir(&home).unwrap();
        Self {
            _temp: temp,
            project,
            home,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pinrefs"))
            .args(args)
            .current_dir(&self.project)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env_remove("NO_PROXY")
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn error(&self, args: &[&str], message: &str) {
        let output = self.run(args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert!(
            error["error"].as_str().unwrap().contains(message),
            "{error}"
        );
    }
}

fn assert_bundled(path: &Path) {
    assert_eq!(fs::read(path.join("SKILL.md")).unwrap(), DOC);
    assert_eq!(fs::read(path.join("agents/openai.yaml")).unwrap(), AGENT);
    assert!(path.join(MARKER).is_file());
}

fn assert_listed_path(entry: &Value, expected: &Path) {
    let actual = Path::new(entry["path"].as_str().unwrap())
        .canonicalize()
        .unwrap();
    assert_eq!(actual, expected.canonicalize().unwrap());
}

#[test]
fn defaults_and_shared_client_paths() {
    let sandbox = Sandbox::new();
    let relative = Path::new(".agents/skills").join(NAME);
    let first = sandbox.json(&["skill", "install", "--json"]);
    assert_eq!(first["scope"], "project");
    assert_eq!(first["installations"][0]["status"], "installed");
    assert_eq!(
        first["installations"][0]["targets"],
        serde_json::json!(["codex"])
    );
    assert_bundled(&sandbox.project.join(&relative));
    assert_listed_path(&first["installations"][0], &sandbox.project.join(&relative));
    let again = sandbox.json(&["skill", "install", "amp", "codex", "amp", "--json"]);
    assert_eq!(again["installations"].as_array().unwrap().len(), 1);
    assert_eq!(
        again["installations"][0]["targets"],
        serde_json::json!(["amp", "codex"])
    );
    assert_eq!(again["installations"][0]["status"], "unchanged");

    let legacy = sandbox.home.join(".codex/skills").join(NAME);
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("SKILL.md"), b"Previous user installation").unwrap();
    let global = sandbox.json(&["skill", "install", "--global", "--json"]);
    assert_eq!(global["scope"], "user");
    assert_bundled(&sandbox.home.join(relative));
    assert_eq!(
        fs::read(legacy.join("SKILL.md")).unwrap(),
        b"Previous user installation"
    );

    let human = sandbox.run(&["skill", "install"]);
    assert!(human.status.success());
    assert!(
        String::from_utf8_lossy(&human.stdout).contains("Already installed pinterest-research")
    );
}

#[test]
fn list_and_install_cover_every_mapped_destination() {
    let sandbox = Sandbox::new();
    let embedded: Value = serde_json::from_str(include_str!("../skills/clients.json")).unwrap();
    assert_eq!(embedded.as_array().unwrap().len(), 80);
    assert_eq!(
        sandbox.json(&["skill", "list", "--json"])["clients"],
        embedded
    );
    let human = sandbox.run(&["skill", "list"]);
    assert!(human.status.success());
    assert!(String::from_utf8_lossy(&human.stdout).contains("Codex"));

    for (scope, base) in [("project", &sandbox.project), ("user", &sandbox.home)] {
        let mut args = vec!["skill", "install", "--json"];
        if scope == "user" {
            args.push("--global");
        }
        let mut expected = BTreeSet::new();
        for client in embedded.as_array().unwrap() {
            if let Some(root) = client[scope].as_str() {
                args.push(client["id"].as_str().unwrap());
                expected.insert(base.join(root).join(NAME));
            }
        }
        let output = sandbox.json(&args);
        let entries = output["installations"].as_array().unwrap();
        assert_eq!(entries.len(), expected.len());
        let actual: BTreeSet<_> = entries
            .iter()
            .map(|entry| {
                assert_eq!(entry["status"], "installed");
                Path::new(entry["path"].as_str().unwrap())
                    .canonicalize()
                    .unwrap()
            })
            .collect();
        for dest in expected {
            assert_bundled(&dest);
            assert!(actual.contains(&dest.canonicalize().unwrap()));
        }
    }
}

#[test]
fn custom_directory_dry_run_and_argument_errors() {
    let sandbox = Sandbox::new();
    let root = "other Client/自定义 Skills";
    let base = sandbox.project.join(root);
    let plan = sandbox.json(&["skill", "install", "--dir", root, "--dry-run", "--json"]);
    assert_eq!(plan["scope"], "custom");
    assert_eq!(plan["dry_run"], true);
    assert_eq!(plan["installations"][0]["status"], "would_install");
    assert!(!sandbox.project.join("other Client").exists());

    let actual = sandbox.json(&["skill", "install", "--dir", root, "--json"]);
    assert_eq!(actual["installations"][0]["status"], "installed");
    assert_bundled(&base.join(NAME));
    assert_listed_path(&actual["installations"][0], &base.join(NAME));

    sandbox.error(
        &["skill", "install", "codex", "--dir", "error", "--json"],
        "cannot be used with",
    );
    sandbox.error(
        &["skill", "install", "--global", "--dir", "error", "--json"],
        "cannot be used with",
    );
    sandbox.error(
        &["skill", "install", "codex", "unknown-client", "--json"],
        "Unknown skill client",
    );
    sandbox.error(
        &["skill", "install", "codex", "eve", "--global", "--json"],
        "does not support user-level",
    );
    assert!(!sandbox.project.join(".agents").exists());
    assert!(!sandbox.project.join("error").exists());
    assert!(!sandbox.home.join(".agents").exists());
}

#[test]
fn conflicts_leave_every_destination_untouched() {
    let sandbox = Sandbox::new();
    let mine = sandbox.project.join(".claude/skills").join(NAME);
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("SKILL.md"), b"Custom skill").unwrap();
    let args = ["skill", "install", "codex", "claude-code", "--json"];
    sandbox.error(&args, "An unmanaged skill already exists");
    assert!(!sandbox.project.join(".agents").exists());
    assert_eq!(fs::read(mine.join("SKILL.md")).unwrap(), b"Custom skill");
    assert!(!mine.join(MARKER).exists());

    let installed = sandbox.project.join(".agents/skills").join(NAME);
    sandbox.json(&["skill", "install", "--json"]);
    fs::write(
        installed.join("agents/openai.yaml"),
        b"Hand-edited metadata",
    )
    .unwrap();
    sandbox.error(
        &["skill", "install", "codex", "vscode", "--json"],
        "has been modified",
    );
    assert!(!sandbox.project.join(".github").exists());
    assert_eq!(
        fs::read(installed.join("agents/openai.yaml")).unwrap(),
        b"Hand-edited metadata"
    );
}

#[test]
fn unmodified_previous_installation_can_be_updated() {
    let sandbox = Sandbox::new();
    sandbox.json(&["skill", "install", "--json"]);
    let dest = sandbox.project.join(".agents/skills").join(NAME);
    let older = b"Bundled skill from an earlier release";
    fs::write(dest.join("SKILL.md"), older).unwrap();
    let mark = dest.join(MARKER);
    let mut stamp: Value = serde_json::from_slice(&fs::read(&mark).unwrap()).unwrap();
    stamp["sha256"][0] = serde_json::json!(format!("{:x}", Sha256::digest(older)));
    fs::write(mark, serde_json::to_vec(&stamp).unwrap()).unwrap();
    let preview = sandbox.json(&["skill", "install", "--dry-run", "--json"]);
    assert_eq!(preview["installations"][0]["status"], "would_update");
    assert_eq!(fs::read(dest.join("SKILL.md")).unwrap(), older);
    let result = sandbox.json(&["skill", "install", "--json"]);
    assert_eq!(result["installations"][0]["status"], "updated");
    assert_bundled(&dest);
    assert_eq!(
        sandbox.json(&["skill", "install", "--json"])["installations"][0]["status"],
        "unchanged"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_directories_and_installed_files_are_rejected() {
    use std::os::unix::fs::symlink;

    let sandbox = Sandbox::new();
    symlink(&sandbox.home, sandbox.project.join("redirect")).unwrap();
    sandbox.error(
        &["skill", "install", "--dir", "redirect/subdir", "--json"],
        "symbolic link",
    );
    sandbox.error(
        &["skill", "install", "--dir", "redirect/../custom", "--json"],
        "symbolic link",
    );
    assert!(!sandbox.home.join("subdir").exists());
    assert!(!sandbox.project.join("custom").exists());

    sandbox.json(&["skill", "install", "--json"]);
    let dest = sandbox.project.join(".agents/skills").join(NAME);
    let outside = sandbox.home.join("original.yaml");
    fs::rename(dest.join("agents/openai.yaml"), &outside).unwrap();
    symlink(&outside, dest.join("agents/openai.yaml")).unwrap();
    sandbox.error(&["skill", "install", "--json"], "symbolic link");
    assert_eq!(fs::read(outside).unwrap(), AGENT);
}
