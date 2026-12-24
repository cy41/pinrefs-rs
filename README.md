![Pinrefs — a Pinterest CLI for offline galleries](docs/banner.svg)

[![npm version](https://img.shields.io/npm/v/pinrefs?style=flat&logo=npm&logoColor=white&labelColor=cb3837&color=25241f)](https://www.npmjs.com/package/pinrefs) [![Build and tests](https://img.shields.io/github/actions/workflow/status/cy41/pinrefs-rs/check.yml?branch=main&style=flat&label=CI&logo=githubactions&logoColor=white&labelColor=25241f&color=197358)](https://github.com/cy41/pinrefs-rs/actions/workflows/check.yml) [![AI skills](docs/badges/skills.svg)](docs/skills.md) [![macOS · Linux · Windows](docs/badges/platforms.svg)](#native-downloads) [![MIT license](docs/badges/license.svg)](LICENSE)

**English** · [简体中文](docs/README.zh-CN.md) · [Download v1.1.2](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2) · [Commands](#commands) · [AI use cases](#use-with-an-ai-assistant) · [CLI reference](docs/cli.md)

**Pinrefs** turns a Pinterest search, a public board or a single Pin into a folder you can browse offline. Each image keeps its dimensions and source link. Identical files share one copy.

```sh
pinrefs search "Swiss poster design" -n 10 --download -o ./posters
```

Open **`posters/index.html`**. Filter by orientation, click a print to zoom, use ← and → to flip through the selection, and press Esc to return. The gallery below uses ten original posters created for this demo. Live results will vary.

![Paper Studies. An offline gallery with ten poster designs, orientation filters and source links.](docs/gallery.png)

## Install

With [npm](https://www.npmjs.com/package/pinrefs) and Node.js 20 or newer, install the CLI and choose your assistant. The example installs the skill in the current project.

```sh
npm install -g pinrefs
pinrefs --version
pinrefs skill install codex claude-code
```

For a single project without a global npm installation, use `npx --yes pinrefs@1.1.2 skill install codex` and run other commands through the same npx prefix. The client needs access to the CLI for live searches.

### Native downloads

Choose the [release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2) for your computer. The native app runs without Python, Node.js, a browser extension or a Pinterest login.

| Computer | Download |
| --- | --- |
| macOS | [Apple silicon](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-aarch64-apple-darwin.tar.gz) · [Intel](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-apple-darwin.tar.gz) |
| Linux with glibc | [x64](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-unknown-linux-gnu.tar.gz) · [ARM64](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-aarch64-unknown-linux-gnu.tar.gz) |
| Windows | [x64 ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-pc-windows-msvc.zip) |

**macOS and Linux** — Extract the archive and run `./install.sh` from that folder. It installs the CLI at `~/.local/bin/pinrefs` and the [Codex skill](docs/skills.md#native-installer-on-macos-and-linux) at `~/.agents/skills/pinterest-research`. Make sure `~/.local/bin` is on your `PATH`.

**Windows** — Extract the ZIP. In PowerShell, run `.\pinrefs.exe --version`. Use `.\pinrefs.exe` in place of `pinrefs` below or add its folder to `Path`.

You can check the [SHA-256 digests](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SHA256SUMS) before installing. The macOS build is not Apple-notarized. The Windows build is unsigned.

<details>
<summary>Install with npm offline</summary>

Download and extract the [offline npm bundle](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-npm-offline.zip). It contains the launcher and all five platform packages. With Node.js 20 or newer, open a terminal in the extracted folder and install **only the launcher and your platform package**.

This example is for Apple silicon. For other platforms, replace `darwin-arm64` with `darwin-x64`, `linux-arm64`, `linux-x64` or `win32-x64`.

```sh
npm install -g --offline --ignore-scripts --no-audit --no-fund ./pinrefs-1.1.2.tgz ./pinrefs-darwin-arm64-1.1.2.tgz
pinrefs --version
```

</details>

<details>
<summary>Build from source with Rust 1.89 or newer</summary>

```sh
git clone --branch v1.1.2 --depth 1 https://github.com/cy41/pinrefs-rs.git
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
| `skill list` | `pinrefs skill list --json` | Show client IDs and supported installation paths. |
| `skill install` | `pinrefs skill install cursor claude-code --global` | Install the bundled skill in your user directories. |
| `resume` | `pinrefs resume ./refs` | Reuse verified files, fetch missing or damaged images and rebuild the page. |

### High-resolution images and motion

In a build with `--media` in `pinrefs search --help`, filter by the shorter edge in pixels or collect playable references. Use `--media all` for a mix, `--media video` for videos alone or `--media animation` for animated images.

```sh
pinrefs search "Swiss poster design" --media image --min-side 1080 --download -o ./hires
pinrefs search "UI interaction animation" --media motion --download -o ./motion
```

Click an enlarged image to see it at 100%. Videos play muted with native controls. [Supported formats and limits](docs/cli.md#resolution-and-motion)

### Choose images from a saved preview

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

With the skill installed, try asking **“Design two layouts for a podcast player”** or **“Compare how running apps show weekly progress.”** Assistants that select skills automatically can look up public references for UI design, visual inspiration, mood boards and competitive research without you naming Pinterest. The skill asks them to link the examples they use and check current product features against primary sources.

**Local agents** need the CLI for live searches. **Chat apps** can work from uploaded images, previews and manifests without a terminal. Visual critique requires access to the images.

```sh
pinrefs skill list
pinrefs skill install codex claude-code cursor gemini-cli github-copilot --dry-run
pinrefs skill install codex claude-code cursor gemini-cli github-copilot
```

The installer bundles one skill and 80 installation targets. It combines shared paths, works offline and protects local edits. Use `--global` for a user-level install. Start a new conversation after installation.

| Where you work | How to start |
| --- | --- |
| Codex, Claude Code, Copilot, Cursor, Gemini CLI, OpenCode, TRAE, Kiro, OpenClaw and other local clients | Run `pinrefs skill install` with the IDs from `pinrefs skill list`. |
| Claude, Claude Desktop and Cowork | Import the [folder ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research.zip). |
| Gemini, Microsoft 365 Copilot Chat and Perplexity Computer | Import [SKILL.md](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SKILL.md) or the [root ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research-root.zip). |
| ChatGPT workspaces with Skills enabled, Kimi Work and other chat apps | Use the [app-specific guide](docs/skills.md) or paste the [plain instructions](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-instructions.txt). |

Support depends on your client, account and workspace settings. [See client paths, import options and a quick test](docs/skills.md).

**Try this in a chat without a shell**

> I attached a manifest and three screenshots. Match the screenshots to the records using filenames or visible evidence. Give me the source link and one layout observation for each match. Flag anything you cannot identify. Do not assume the other images are present.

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

Pinrefs is independent of Pinterest. Public search and board previews read the first batch of up to 50 results. Without a media option, video Pins yield still covers. Some guest IDs cannot be opened directly. Respect access limits and the rights of creators. A Pin link or account name alone does not establish authorship or permission.

[Contribute](CONTRIBUTING.md) · [Report an issue](https://github.com/cy41/pinrefs-rs/issues) · [Security](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
