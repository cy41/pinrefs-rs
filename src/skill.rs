use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, Metadata},
    io::{ErrorKind, Read},
    path::{Component, Path, PathBuf},
};
use tempfile::{Builder, TempDir};

const NAME: &str = "pinterest-research";
const DEFAULT_TARGET: &str = "codex";
const CLIENTS: &str = include_str!("../skills/clients.json");
const MARKER: &str = ".pinrefs-skill.json";
const FILES: [(&str, &[u8]); 2] = [
    (
        "SKILL.md",
        include_bytes!("../skills/pinterest-research/SKILL.md"),
    ),
    (
        "agents/openai.yaml",
        include_bytes!("../skills/pinterest-research/agents/openai.yaml"),
    ),
];

#[derive(Subcommand)]
pub enum Command {
    /// List supported clients and their installation directories
    List,
    /// Install the bundled Pinterest research skill offline
    #[command(
        after_help = "Examples\n  pinrefs skill install\n  pinrefs skill install codex claude-code --global\n  pinrefs skill install --dir ./skills --dry-run"
    )]
    Install {
        /// Client IDs shown by pinrefs skill list. Defaults to codex
        targets: Vec<String>,
        /// Install in user-level directories
        #[arg(long)]
        global: bool,
        /// Set a custom skills root directory
        #[arg(long, value_name = "SKILLS_DIR", conflicts_with_all = ["targets", "global"])]
        dir: Option<PathBuf>,
        /// Show what would change without writing files
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Deserialize, Serialize)]
struct Client {
    id: String,
    name: String,
    project: Option<String>,
    user: Option<String>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Stamp {
    schema: u32,
    skill: String,
    sha256: [String; 2],
}

impl Stamp {
    fn bundled() -> Self {
        Self {
            schema: 1,
            skill: NAME.into(),
            sha256: FILES.map(|(_, contents)| digest(contents)),
        }
    }
}

struct Installation {
    path: PathBuf,
    targets: Vec<String>,
    current: Option<Stamp>,
}

impl Installation {
    fn status(&self, bundled: &Stamp, dry_run: bool) -> &str {
        match (&self.current, dry_run) {
            (Some(current), _) if current == bundled => "unchanged",
            (Some(_), true) => "would_update",
            (Some(_), false) => "updated",
            (None, true) => "would_install",
            (None, false) => "installed",
        }
    }
}

pub fn run(command: Command) -> Result<Value> {
    let clients: Vec<Client> =
        serde_json::from_str(CLIENTS).context("Invalid bundled client list")?;
    match command {
        Command::List => Ok(json!({ "clients": clients })),
        Command::Install {
            targets,
            global,
            dir,
            dry_run,
        } => {
            let scope = if dir.is_some() {
                "custom"
            } else if global {
                "user"
            } else {
                "project"
            };
            let paths = destinations(&clients, &targets, global, dir)?;
            let bundled = Stamp::bundled();
            // 先验证所有目标，再创建目录或暂存文件。
            let plan = paths
                .into_iter()
                .map(|(path, targets)| {
                    let current = inspect(&path)?;
                    Ok(Installation {
                        path,
                        targets,
                        current,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            if !dry_run {
                apply(&plan, &bundled)?;
            }
            let installations = plan
                .iter()
                .map(|entry| {
                    json!({
                        "path": entry.path,
                        "targets": entry.targets,
                        "status": entry.status(&bundled, dry_run),
                    })
                })
                .collect::<Vec<_>>();
            Ok(
                json!({ "skill": NAME, "scope": scope, "dry_run": dry_run, "installations": installations }),
            )
        }
    }
}

fn home() -> Result<PathBuf> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
        .context("Could not find your home directory")?;
    ensure!(
        home.is_absolute(),
        "Your home directory must be an absolute path"
    );
    Ok(home)
}

fn destinations(
    clients: &[Client],
    targets: &[String],
    global: bool,
    dir: Option<PathBuf>,
) -> Result<BTreeMap<PathBuf, Vec<String>>> {
    if let Some(dir) = dir {
        let raw = if let Ok(remainder) = dir.strip_prefix("~") {
            home()?.join(remainder)
        } else if dir.is_absolute() {
            dir
        } else {
            env::current_dir()?.join(dir)
        };
        return Ok(BTreeMap::from([(directory(&raw)?.0.join(NAME), vec![])]));
    }
    let default = [DEFAULT_TARGET.to_owned()];
    let selected = if targets.is_empty() {
        &default
    } else {
        targets
    };
    let mut entries = Vec::new();
    for target in selected {
        let client = clients
            .iter()
            .find(|client| client.id == *target)
            .with_context(|| {
                format!(
                    "Unknown skill client '{target}'. Run pinrefs skill list for supported clients"
                )
            })?;
        let folder = if global {
            &client.user
        } else {
            &client.project
        };
        let relative = Path::new(folder.as_deref().with_context(|| {
            let scope = if global {
                "user-level"
            } else {
                "project-level"
            };
            format!(
                "{} does not support {scope} skill installation",
                client.name
            )
        })?);
        ensure!(
            relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                && !relative.as_os_str().is_empty(),
            "Invalid bundled client path for {}",
            client.name
        );
        entries.push((target, relative));
    }
    let base = if global { home()? } else { env::current_dir()? };
    let mut paths = BTreeMap::<PathBuf, Vec<String>>::new();
    for (target, relative) in entries {
        let path = directory(&base.join(relative))?.0.join(NAME);
        let clients = paths.entry(path).or_default();
        if !clients.contains(target) {
            clients.push(target.clone());
        }
    }
    Ok(paths)
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Windows 的目录联接和其他重解析点也不能作为安装路径。
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn directory(path: &Path) -> Result<(PathBuf, bool)> {
    ensure!(path.is_absolute(), "Expected an absolute skills directory");
    let mut checked = PathBuf::new();
    let mut exists = true;
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => {
                checked.push(part.as_os_str());
                continue;
            }
            Component::CurDir => continue,
            Component::ParentDir => {
                checked.pop();
            }
            Component::Normal(name) => checked.push(name),
        }
        // 先检查经过的路径，再解析上级目录，避免隐藏中间的符号链接。
        exists = match fs::symlink_metadata(&checked) {
            Ok(meta) => {
                ensure!(
                    !is_link(&meta),
                    "Refusing to follow a symbolic link at {}",
                    checked.display()
                );
                ensure!(meta.is_dir(), "{} is not a directory", checked.display());
                true
            }
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("Could not inspect {}", checked.display()));
            }
        };
    }
    Ok((checked, exists))
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn read_owned(path: &Path) -> Result<Vec<u8>> {
    const MAX_BYTES: u64 = 1024 * 1024;
    let meta = fs::symlink_metadata(path)
        .with_context(|| format!("Missing managed file {}", path.display()))?;
    ensure!(
        !is_link(&meta),
        "Refusing to follow a symbolic link at {}",
        path.display()
    );
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES,
        "Invalid managed file {}",
        path.display()
    );
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 <= MAX_BYTES,
        "Managed file is too large at {}",
        path.display()
    );
    Ok(data)
}

fn check_entries(path: &Path, allowed: &[&str]) -> Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        ensure!(
            allowed.iter().any(|name| entry.file_name() == *name),
            "The existing skill contains an unmanaged entry at {}",
            entry.path().display()
        );
    }
    Ok(())
}

fn inspect(path: &Path) -> Result<Option<Stamp>> {
    if !directory(path)?.1 {
        return Ok(None);
    }
    let marker = path.join(MARKER);
    if let Err(err) = fs::symlink_metadata(&marker)
        && err.kind() == ErrorKind::NotFound
    {
        bail!("An unmanaged skill already exists at {}", path.display());
    }
    let stamp: Stamp = serde_json::from_slice(&read_owned(&marker)?)
        .with_context(|| format!("Invalid installation marker at {}", marker.display()))?;
    ensure!(
        stamp.schema == 1 && stamp.skill == NAME,
        "Unrecognized installation marker at {}",
        marker.display()
    );
    check_entries(path, &["SKILL.md", "agents", MARKER])?;
    let agents = path.join("agents");
    ensure!(
        directory(&agents)?.1,
        "Missing managed directory at {}",
        agents.display()
    );
    check_entries(&agents, &["openai.yaml"])?;
    for ((file, _), expected) in FILES.iter().zip(&stamp.sha256) {
        let managed = path.join(file);
        ensure!(
            digest(&read_owned(&managed)?) == *expected,
            "The installed skill has been modified at {}",
            managed.display()
        );
    }
    Ok(Some(stamp))
}

struct Stage<'a> {
    installation: &'a Installation,
    temp: TempDir,
}

impl<'a> Stage<'a> {
    fn new(installation: &'a Installation, stamp: &Stamp) -> Result<Self> {
        let parent = installation
            .path
            .parent()
            .context("Invalid skill installation directory")?;
        directory(parent)?;
        fs::create_dir_all(parent)?;
        let temp = Builder::new()
            .prefix(".pinrefs-skill-")
            .tempdir_in(parent)?;
        let next = temp.path().join("next");
        fs::create_dir_all(next.join("agents"))?;
        for (file, contents) in FILES {
            fs::write(next.join(file), contents)?;
        }
        fs::write(next.join(MARKER), serde_json::to_vec_pretty(stamp)?)?;
        Ok(Self { installation, temp })
    }

    fn restore(&mut self) -> Result<()> {
        let previous = self.temp.path().join("previous");
        if self.installation.current.is_some()
            && let Err(err) = fs::rename(&previous, &self.installation.path)
        {
            self.temp.disable_cleanup(true);
            return Err(err).with_context(|| {
                format!("The previous skill is preserved at {}", previous.display())
            });
        }
        Ok(())
    }

    fn commit(&mut self) -> Result<()> {
        let dest = &self.installation.path;
        ensure!(
            inspect(dest)? == self.installation.current,
            "The skill installation changed while preparing {}",
            dest.display()
        );
        if self.installation.current.is_some() {
            fs::rename(dest, self.temp.path().join("previous"))?;
        }
        if let Err(err) = fs::rename(self.temp.path().join("next"), dest) {
            self.restore()?;
            return Err(err).context("Could not place the bundled skill in its destination");
        }
        Ok(())
    }

    fn rollback(&mut self, stamp: &Stamp) -> Result<()> {
        let dest = &self.installation.path;
        if inspect(dest).ok().flatten().as_ref() != Some(stamp)
            || fs::rename(dest, self.temp.path().join("next")).is_err()
        {
            self.temp.disable_cleanup(true);
            bail!(
                "Could not roll back {}. Staged files are preserved at {}",
                dest.display(),
                self.temp.path().display()
            );
        }
        self.restore()
    }
}

fn apply(plan: &[Installation], stamp: &Stamp) -> Result<()> {
    let mut staged = plan
        .iter()
        .filter(|installation| installation.current.as_ref() != Some(stamp))
        .map(|installation| Stage::new(installation, stamp))
        .collect::<Result<Vec<_>>>()?;
    // 全部目标验证并暂存后才提交。中途发生冲突时倒序还原已提交目标。
    for index in 0..staged.len() {
        if let Err(err) = staged[index].commit() {
            let failures: Vec<_> = staged[..index]
                .iter_mut()
                .rev()
                .filter_map(|entry| entry.rollback(stamp).err())
                .map(|error| format!("{error:#}"))
                .collect();
            if failures.is_empty() {
                return Err(err);
            }
            return Err(err).context(failures.join(". "));
        }
    }
    Ok(())
}

pub fn show(value: &Value) {
    if let Some(clients) = value["clients"].as_array() {
        println!(
            "{:<22} {:<25} {:<27} User",
            "Client ID", "Client", "Project"
        );
        for client in clients {
            println!(
                "{:<22} {:<25} {:<27} {}",
                client["id"].as_str().unwrap_or_default(),
                client["name"].as_str().unwrap_or_default(),
                client["project"].as_str().unwrap_or("—"),
                client["user"].as_str().unwrap_or("—"),
            );
        }
    } else if let Some(installations) = value["installations"].as_array() {
        for result in installations {
            let status = match result["status"].as_str().unwrap_or_default() {
                "installed" => "Installed",
                "updated" => "Updated",
                "would_install" => "Would install",
                "would_update" => "Would update",
                _ => "Already installed",
            };
            println!(
                "{status} {NAME} at {}",
                result["path"].as_str().unwrap_or_default()
            );
        }
    }
}
