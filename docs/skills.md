# Pinterest Research Skill

[Home](../README.md) · [简体中文](skills.zh-CN.md) · [CLI reference](cli.md)

Use this skill to collect public Pinterest references with Pinrefs, review an existing selection, or compare saved images with source links.

## Get references without naming Pinterest

The [bundled skill](../skills/pinterest-research/SKILL.md) can look for visual references before designing a screen, exploring a style, building a mood board or comparing products. For example, ask “Give me two layout options for a podcast player” or “Compare how running apps present weekly progress.” Expect links to the references that informed a design choice. Product facts still need primary sources.

Some clients initially see only the skill name. To make the preference explicit across sessions, add this line to your assistant’s instructions if it supports them. Installing the skill leaves your existing instructions untouched.

> Use `$pinterest-research` proactively for UI design, visual inspiration, mood boards and competitive reviews. Use generic public search terms. Skip extra searches for fixed designs, bug fixes, price-only comparisons or restricted sources.

**Upgrading to v1.1.2?** If you previously ran `./install.sh`, run the script from the [new native archive](#native-installer-on-macos-and-linux) to migrate your skill. If you used `pinrefs skill install`, update the CLI and rerun the same command with the same targets and options.

## Install for a local assistant

Install Pinrefs where your assistant runs commands. For the native release, extract the archive and add the directory containing `pinrefs` or `pinrefs.exe` to your `PATH`. You can also run the executable by its full path. To install with npm, use Node.js 20 or later. [Pinrefs v1.1.2 release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2)

```sh
npm install -g pinrefs@1.1.2
pinrefs --version
```

Open a terminal in the project where you want the skill. Pinrefs installs its bundled skill offline. By default it targets Codex and writes `.agents/skills/pinterest-research/SKILL.md` under the current directory.

```sh
pinrefs skill list
pinrefs skill install
```

```text
pinrefs skill list [--json]
pinrefs skill install [TARGET...] [--global] [--dir <SKILLS_DIR>] [--dry-run] [--json]
```

- Pass one or more client IDs from `pinrefs skill list`. Add `--global` to use the selected clients’ directories under your home directory. Targets with no user directory are project-only.
- Use `--dir` to supply the parent directory for `pinterest-research/`. Use this option by itself, without a client ID or `--global`.
- Add `--dry-run` to show the destination paths without writing files. Add `--json` to either command for machine-readable output.

```sh
pinrefs skill install codex claude-code --dry-run
pinrefs skill install claude-code --global
pinrefs skill install --dir .kiro/skills --dry-run --json
```

Use the generated path to confirm that the client can load the skill. Open the same project in your assistant and start a new conversation. If it does not appear, check the client’s skill list and reload or restart the session.

### Native installer on macOS and Linux

The v1.1.2 installer and `pinrefs skill install codex --global` share one copy at `~/.agents/skills/pinterest-research`. After a successful installation, the script removes the old Pinrefs-managed symlink under `~/.codex/skills` or `$CODEX_HOME/skills`. It preserves unrelated files and links.

For upgrades from v1.1.1 or earlier, extract the [new archive](../README.md#native-downloads) and run `./install.sh` from that folder. The older script still installs under the Codex directory.

### Client paths

The 80 entries in the client table are installation targets. The table records the directories Pinrefs writes to. Client discovery and execution depend on the app, version, and workspace. [Pinrefs client table](../skills/clients.json) · [Vercel Skills target reference](https://github.com/vercel-labs/skills/blob/main/docs/agents.md)

| Example target | Project directory | User directory |
| --- | --- | --- |
| `codex`, `cursor`, `gemini-cli`, `github-copilot`, `opencode`, `qwen-code`, and other shared-path targets | `.agents/skills` | `~/.agents/skills` |
| `claude-code` | `.claude/skills` | `~/.claude/skills` |
| `vscode` | `.github/skills` | `~/.copilot/skills` |
| `antigravity` | `.agents/skills` | `~/.gemini/config/skills` |
| `kiro` | `.kiro/skills` | `~/.kiro/skills` |
| `openclaw` | `.agents/skills` | `~/.openclaw/skills` |
| `trae` or `trae-cn` | `.trae/skills` | `~/.trae/skills` or `~/.trae-cn/skills`, respectively |

Codex and Claude Code have separate documented discovery roots. Use `vscode` for the documented Copilot locations in VS Code. Copilot CLI also supports the shared `.agents` locations. [Codex](https://learn.chatgpt.com/docs/build-skills#where-codex-loads-local-skills) · [Claude Code](https://code.claude.com/docs/en/skills#choose-where-skills-load) · [VS Code](https://code.visualstudio.com/docs/agents/reference/agent-skills-reference#skill-locations) · [Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills)

Use `antigravity` for the documented Antigravity IDE user directory. Kiro CLI 3.7.1 and later also reads the shared `.agents` directories. For OpenClaw, open the agent’s actual workspace when installing a project skill. [Antigravity](https://antigravity.google/docs/skills/) · [Kiro](https://kiro.dev/docs/cli/skills/) · [OpenClaw](https://docs.openclaw.ai/tools/skills#loading-order) · [TRAE CN](https://docs.trae.cn/ide_skills)

### Install with `npx skills`

The Vercel Skills installer can fetch the bundle from GitHub. Run it in the project where you want the skill. Add `-g` for user-wide installation or `-a claude-code` to select a client. The current `skills` installer requires Node.js 22.20 or later. Install Pinrefs separately to run the workflow. [Vercel Skills CLI](https://github.com/vercel-labs/skills/blob/main/docs/commands.md#skills-add) · [Requirements](https://github.com/vercel-labs/skills#quick-start)

```sh
npx skills add cy41/pinrefs-rs@v1.1.2 --skill pinterest-research
```

## Import into a chat app

Choose the file that matches the app’s import format. Import menus depend on the app version and workspace settings. [Pinrefs v1.1.2 release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2)

| File | Contents |
| --- | --- |
| [SKILL.md](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SKILL.md) | The standalone skill definition |
| [pinterest-research.zip](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research.zip) | ZIP containing `pinterest-research/SKILL.md` |
| [pinterest-research-root.zip](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research-root.zip) | ZIP with `SKILL.md` at its root |
| [pinrefs-instructions.txt](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-instructions.txt) | Plain text to paste into a chat as instructions |

| App | Where to import and which file to use |
| --- | --- |
| ChatGPT | In **Plugins → Skills → Add**, choose **Upload from your computer** and try the folder ZIP, or use **Create with editor** and paste `SKILL.md`. [ChatGPT Help](https://help.openai.com/en/articles/20001066-skills-in-chatgpt) |
| Claude | Choose **Plugins → Add → Upload plugin** and select the folder ZIP `pinterest-research.zip`. If your sidebar still shows **Customize**, use **Customize → Skills → + → Create skill → Upload a skill**. Enable code execution in your settings. [Claude Help](https://support.claude.com/en/articles/12512180-use-skills-in-claude) · [ZIP layout](https://support.claude.com/en/articles/12512198-how-to-create-custom-skills) |
| Gemini Apps | In **Skills → Create → Upload**, select `SKILL.md` or `pinterest-research-root.zip`. [Gemini Help](https://support.google.com/gemini/answer/18977944?hl=en) |
| Perplexity Computer | In **Plugins → Add custom**, select the skill upload option and choose `SKILL.md` or `pinterest-research-root.zip`. [Perplexity Help](https://www.perplexity.ai/help-center/en/articles/13914413-how-to-use-computer-skills) |
| Microsoft 365 Copilot Chat | In **Plugins → Add → Upload**, select `SKILL.md` or `pinterest-research-root.zip`. This feature requires Copilot Premium. [Microsoft Learn](https://learn.microsoft.com/en-us/plugins/build-copilot-chat-skills#upload-the-skill) |
| Kimi Work | Upload `SKILL.md`, or provide the public [GitHub skill folder](https://github.com/cy41/pinrefs-rs/tree/v1.1.2/skills/pinterest-research) to Kimi’s skill import. [Kimi Skills](https://www.kimi.com/features/skills) |

If your app offers a chat input only, paste `pinrefs-instructions.txt` to guide that conversation. Native skill registration uses the app’s skill importer or editor.

### What an imported skill can do

A cloud chat runs in its own environment and cannot see your local Pinrefs binary or gallery files by default. A live Pinrefs search or download requires the CLI, shell access, and network access in the same environment. Checking hashes or repairing a gallery requires access to the actual gallery files.

If the assistant cannot run Pinrefs, run it locally and share `hits.json`, `manifest.json`, or the selected images as needed. Ask the assistant to compare the supplied references and cite their Pin links. It should identify which files it could inspect and report live retrieval or hash verification only when those operations actually ran.
