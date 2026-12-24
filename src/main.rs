mod gallery;
mod hls;
mod library;
mod media;
mod model;
mod mp4;
mod network;
mod skill;
mod source;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "pinrefs",
    version,
    about = "Collect Pinterest design references in offline galleries",
    after_help = "Examples\n  pinrefs search \"mobile onboarding\" -n 12 --json > hits.json\n  pinrefs save hits.json --pick 2,5,8 -o ./refs\n  pinrefs list ./refs\n  pinrefs verify ./refs\n  pinrefs resume ./refs"
)]
struct Cli {
    /// Output results as JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Preview Pinterest search results, a public board, or a single Pin
    #[command(
        after_help = "Examples\n  pinrefs search \"mobile onboarding\" -n 12 --json > hits.json\n  pinrefs search \"mobile onboarding\" -n 6 --min-side 1080 --download -o ./refs\n  pinrefs search \"UI motion design\" --media motion --download -o ./motion\n  pinrefs search https://www.pinterest.com/panora_watch/uiux/ -n 6\n  pinrefs search https://www.pinterest.com/pin/177962622755068364/"
    )]
    Search {
        /// Search keywords or a Pinterest HTTPS URL
        #[arg(value_name = "QUERY_OR_URL")]
        query: String,
        /// Maximum results to request and display (1–50). A Pin URL returns one item
        #[arg(short = 'n', long, value_name = "COUNT", default_value_t = 12)]
        limit: usize,
        /// Select media. Use all for a mix or motion for animations and videos. Omit for images and video covers
        #[arg(long, value_enum)]
        media: Option<source::Media>,
        /// Require at least this many pixels on the shorter side
        #[arg(long, value_name = "PIXELS", value_parser = clap::value_parser!(u32).range(1..))]
        min_side: Option<u32>,
        /// Download results and build a gallery
        #[arg(long)]
        download: bool,
        /// Output directory for the gallery
        #[arg(short, long, requires = "download")]
        output: Option<PathBuf>,
    },
    /// Save a search preview or import JSON from pinterest-dl
    #[command(
        after_help = "Examples\n  pinrefs save hits.json --pick 2,5,8 --title \"Mobile onboarding\" -o ./refs\n  pinrefs search \"mobile onboarding\" --json | pinrefs save - -o ./refs"
    )]
    Save {
        /// Path to preview JSON. Use "-" to read from standard input
        input: PathBuf,
        /// Comma-separated item numbers starting at 1, such as 2,5,8
        #[arg(long, value_name = "NUMBERS")]
        pick: Option<String>,
        /// Custom gallery title
        #[arg(long)]
        title: Option<String>,
        /// Output directory for the gallery
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// List items from a saved manifest offline
    #[command(after_help = "Example\n  pinrefs list ./refs --json")]
    List {
        /// Path to the gallery directory
        directory: PathBuf,
    },
    /// Verify media dimensions, format, and SHA-256 hashes offline
    #[command(after_help = "Example\n  pinrefs verify ./refs")]
    Verify {
        /// Path to the gallery directory
        directory: PathBuf,
    },
    /// Download missing or damaged files and rebuild the gallery
    #[command(after_help = "Example\n  pinrefs resume ./refs")]
    Resume {
        /// Path to the gallery directory
        directory: PathBuf,
    },
    /// List supported clients and install the bundled agent skill
    Skill {
        #[command(subcommand)]
        cmd: skill::Command,
    },
}

fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .context("Could not find your home directory. Specify an output directory with --output")
}

fn path(p: &Path) -> Result<PathBuf> {
    let expanded = if let Ok(relative) = p.strip_prefix("~") {
        home()?.join(relative)
    } else {
        p.to_owned()
    };
    Ok(std::path::absolute(expanded)?)
}

fn save(plan: model::Plan, output: Option<PathBuf>) -> Result<Value> {
    let root = if let Some(out) = output {
        out
    } else {
        let base = match env::var_os("PINREFS_HOME") {
            Some(value) => PathBuf::from(value),
            None => home()?.join(".local/share/pinrefs"),
        };
        base.join(plan.directory()?)
    };
    library::archive(&path(&root)?, Some(plan), network::fetch)
}

fn run(cmd: Command) -> Result<Value> {
    match cmd {
        Command::Search {
            query,
            limit,
            media,
            min_side,
            download,
            output,
        } => {
            let filter = source::Filter {
                media,
                min_side: min_side.unwrap_or_default(),
            };
            let plan = source::search(&query, limit, filter, &mut network::get_text)?;
            if download {
                save(plan, output)
            } else {
                let mut value = serde_json::to_value(&plan)?;
                value["count"] = json!(plan.items.len());
                Ok(value)
            }
        }
        Command::Save {
            input,
            pick,
            title,
            output,
        } => {
            let input = if input == Path::new("-") {
                input
            } else {
                path(&input)?
            };
            let mut plan = library::read_input(&input, false)?;
            if let Some(pick) = pick {
                plan.select(&pick)?;
            }
            if let Some(title) = title {
                let title = model::clean(&title, 200);
                if !title.is_empty() {
                    plan.title = title;
                }
            }
            save(plan, output)
        }
        Command::List { directory } => library::list(&path(&directory)?, false),
        Command::Verify { directory } => library::list(&path(&directory)?, true),
        Command::Resume { directory } => library::archive(&path(&directory)?, None, network::fetch),
        Command::Skill { cmd } => skill::run(cmd),
    }
}

fn incomplete(out: &Value) -> bool {
    ["invalid", "pending"]
        .iter()
        .any(|k| out[k].as_array().is_some_and(|v| !v.is_empty()))
}

fn count_label(count: u64, noun: &str) -> String {
    let suffix = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{suffix}")
}

fn show(out: &Value, details: bool) {
    println!(
        "{} · {}",
        out["title"].as_str().unwrap_or_default(),
        count_label(out["count"].as_u64().unwrap_or_default(), "item")
    );
    if details && let Some(items) = out["items"].as_array() {
        for (n, item) in items.iter().enumerate() {
            let name = ["caption", "title", "alt", "pinner", "id"]
                .into_iter()
                .filter_map(|k| item[k].as_str())
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            let label = match item["kind"].as_str() {
                Some("video_cover") => "  Video cover".into(),
                Some("video") => "  Video".into(),
                _ if item["frames"].as_u64().is_some_and(|n| n > 1) => {
                    format!("  Animation ({} frames)", item["frames"])
                }
                Some("animation") => "  Animation".into(),
                _ => String::new(),
            };
            println!(
                "{:2}. {:.80}  {} × {}{label}\n    {}",
                n + 1,
                name,
                item["width"],
                item["height"],
                item["pin_url"].as_str().unwrap_or_default()
            );
        }
    }
    if let Some(unique) = out["unique_count"].as_u64() {
        let gallery = out["gallery"]
            .as_str()
            .or_else(|| out["manifest"].as_str())
            .unwrap_or_default();
        let has_video = out["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| i["kind"] == "video"));
        let noun = if has_video {
            "unique file"
        } else {
            "unique image"
        };
        println!("{}    {gallery}", count_label(unique, noun));
    }
    if let Some(downloaded) = out.get("downloaded") {
        println!("Downloaded {downloaded} · Reused {}", out["cached"]);
    }
    if let Some(changed) = out["changed"].as_array() {
        eprintln!(
            "Saved {} with a new SHA-256 hash",
            count_label(changed.len() as u64, "repaired item")
        );
    }
    if let Some(failed) = out["failed"].as_array() {
        for failure in failed {
            eprintln!(
                "Item {}  {}",
                failure["index"],
                failure["error"].as_str().unwrap_or_default()
            );
        }
    }
    if incomplete(out) {
        eprintln!(
            "Invalid items {} · Pending downloads {}",
            out["invalid"], out["pending"]
        );
    }
}

fn report(message: &str, json: bool) {
    if json {
        eprintln!("{}", json!({"error":message}))
    } else {
        eprintln!("{message}")
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) if e.use_stderr() && env::args_os().any(|v| v == "--json") => {
            report(&e.to_string(), true);
            return ExitCode::from(2);
        }
        Err(e) => e.exit(),
    };
    let details = matches!(
        cli.cmd,
        Command::List { .. }
            | Command::Search {
                download: false,
                ..
            }
    );
    let is_skill = matches!(cli.cmd, Command::Skill { .. });
    match run(cli.cmd) {
        Ok(out) => {
            if cli.json {
                println!("{out:#}")
            } else if is_skill {
                skill::show(&out);
            } else {
                show(&out, details);
            }
            if incomplete(&out) {
                ExitCode::from(5)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            report(&format!("{e:#}"), cli.json);
            ExitCode::from(
                if e.is::<std::io::Error>() || e.is::<network::NetworkError>() {
                    4
                } else {
                    2
                },
            )
        }
    }
}
