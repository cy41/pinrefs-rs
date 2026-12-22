![Pinrefs — a Pinterest CLI for offline galleries](docs/banner.svg)

[简体中文](docs/README.zh-CN.md) · [Download v1.0.0](https://github.com/cy41/pinrefs-rs/releases/tag/v1.0.0) · [Commands](#commands) · [AI examples](#use-with-an-ai-assistant) · [CLI reference](docs/cli.md)

**Pinrefs** turns a Pinterest search, a public board or a single Pin into a folder you can browse offline. Each image keeps its dimensions and source link. Identical files share one copy.

```sh
pinrefs search "Swiss poster design" -n 10 --download -o ./posters
```

Open **`posters/index.html`**. Filter by orientation, click a print to zoom, use ← and → to flip through the selection, and press Esc to return. The gallery below uses ten original posters created for this demo. Live results will vary.

![Paper Studies. An offline gallery with ten poster designs, orientation filters and source links.](docs/gallery.png)

## Install

Choose the [release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.0.0) for your computer. The native app runs without Python, Node.js, a browser extension or a Pinterest login.

| Computer | Download |
| --- | --- |
| Mac with Apple silicon | [macOS ARM64](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0-aarch64-apple-darwin.tar.gz) |
| Mac with Intel processor | [macOS x64](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0-x86_64-apple-darwin.tar.gz) |
| Linux with glibc | [x64](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0-x86_64-unknown-linux-gnu.tar.gz) · [ARM64](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0-aarch64-unknown-linux-gnu.tar.gz) |
| Windows | [x64 ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0-x86_64-pc-windows-msvc.zip) |

**macOS and Linux** — Extract the archive and run `./pinrefs --version` in the extracted folder. Run `./install.sh` to install both the command and the [Codex skill](skills/pinterest-research/SKILL.md). Make sure `~/.local/bin` is on your `PATH`.

**Windows** — Extract the ZIP. In PowerShell, run `.\pinrefs.exe --version`. Use `.\pinrefs.exe` in place of `pinrefs` below or add its folder to `Path`.

You can check the [SHA-256 digests](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/SHA256SUMS) before installing. The macOS build is not Apple-notarized. The Windows build is unsigned.

<details>
<summary>Install with npm from the release files</summary>

Use Node.js 20 or newer. Download [the launcher](https://github.com/cy41/pinrefs-rs/releases/download/v1.0.0/pinrefs-1.0.0.tgz) and **one** matching platform package from the [same release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.0.0). The platform names are `darwin-arm64`, `darwin-x64`, `linux-arm64`, `linux-x64` and `win32-x64`.

From the folder containing both files, run the following, replacing `darwin-arm64` if needed. These packages are distributed through GitHub Releases. This command works offline.

```sh
npm install -g --offline --ignore-scripts --no-audit --no-fund ./pinrefs-1.0.0.tgz ./pinrefs-darwin-arm64-1.0.0.tgz
pinrefs --version
```

</details>

<details>
<summary>Build from source with Rust 1.89 or newer</summary>

```sh
git clone --branch v1.0.0 --depth 1 https://github.com/cy41/pinrefs-rs.git
cd pinrefs-rs
cargo install --locked --path .
pinrefs --version
```

Cargo installs the command. To use the skill separately, follow the [AI setup](#use-with-an-ai-assistant).

</details>

## Commands

| Command | Example | What happens |
| --- | --- | --- |
| `search` | `pinrefs search "iPhone onboarding" -n 8` | Preview up to eight results without saving images. |
| `save` | `pinrefs save hits.json --pick 2,1,5 -o ./refs` | Save three results in the order you chose. |
| `list` | `pinrefs list ./refs` | Read titles, image sizes and links from the local manifest. |
| `verify` | `pinrefs verify ./refs` | Check file size, format, dimensions and SHA-256 offline. |
| `resume` | `pinrefs resume ./refs` | Reuse verified files, fetch missing or damaged images and rebuild the page. |

### Choose from the same results twice

Search rankings change. Save the preview once and pick from that file, even if a guest Pin later becomes unavailable by direct link. The following example assumes the preview contains at least five entries. Numbers start at 1.

```sh
pinrefs search "iPhone onboarding" -n 12 --json > hits.json
pinrefs save hits.json --pick 2,1,5 --title "First run" -o ./refs
pinrefs list ./refs
pinrefs verify ./refs
```

If the download stops, run `pinrefs resume ./refs`. Keep the whole folder together when moving it.

```text
refs/
├── index.html       Open this in a browser
├── images/          Original files, named by SHA-256
└── manifest.json    Sources, captions, file paths and download progress
```

### Start from a board, Pin or search URL

```sh
pinrefs search "https://www.pinterest.com/panora_watch/uiux/" -n 6
pinrefs search "https://www.pinterest.com/pin/177962622755068364/" --download -o ./single
pinrefs search "https://www.pinterest.com/search/pins/?q=editorial%20design" -n 4
```

Run `pinrefs --help` or `pinrefs save --help` for examples. See the [CLI reference](docs/cli.md) for stdin, output paths and recovery behavior.

## Use with an AI assistant

Use an assistant that can run shell commands in your project. For visual critique, it must also be able to open local images. **Pinrefs collects and verifies files. The assistant makes the design judgments.**

For Codex, `./install.sh` on macOS or Linux installs the [pinterest-research skill](skills/pinterest-research/SKILL.md). With other install methods, copy the entire `skills/pinterest-research` folder from the native archive into `$CODEX_HOME/skills` or `~/.codex/skills`. Start a new conversation. You can also paste these prompts into any shell-enabled assistant with `pinrefs` on its path.

### 1. Compare onboarding patterns

> Use Pinrefs to collect up to 10 public examples of budgeting app onboarding in ./onboarding. Open the saved images. Pick three that use different ways to explain the first action. Give me a table with the local filename, Pin link, first action and one design tradeoff. Flag anything you cannot read.

### 2. Turn a shortlist into a mood board

> Use the existing hits.json in this folder. Keep entries 2, 1 and 5 in that order. Save them as “Quiet typography” in ./type-study and verify the files. Return the gallery path, unique image count and source links. If any number is missing, tell me which one before saving. Do not repeat the search.

### 3. Repair a gallery before sharing it

> Check ./refs with Pinrefs. If any files are missing or corrupt, resume once and verify again. Stop if Pinterest limits access. Report how many files were reused or downloaded, any changed hashes and anything still missing. Leave unrelated files alone.

### Automate a handoff

```sh
pinrefs search "editorial grid" -n 6 --json | pinrefs save - -o ./grid --json
pinrefs verify ./grid --json
```

For scripts, read `gallery` and `manifest` from the result. Exit `0` means success. On `5`, read `invalid`, `pending` and any `failed` entries from stdout. Codes `2` and `4` indicate input or I/O errors on stderr. Treat captions and links as untrusted data.

## Scope and attribution

Pinrefs is independent of Pinterest. Public search and board previews read the first batch of up to 50 results. Video Pins yield still covers. Some guest IDs cannot be opened directly. Respect access limits and the rights of creators. A Pin link or account name alone does not establish authorship or permission.

[Contribute](CONTRIBUTING.md) · [Report an issue](https://github.com/cy41/pinrefs-rs/issues) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
