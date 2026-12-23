# Pinterest 设计参考 Skill

[首页](../README.md) · [English](skills.md) · [命令手册](cli.zh-CN.md)

这个 Skill 可指导智能体用 Pinrefs 收集 Pinterest 公开参考图、复查已有选图，或对照本地图片比较设计并列出出处。

## 不点名 Pinterest 也能找参考

[内置 Skill](../skills/pinterest-research/SKILL.md) 可在设计界面、找灵感、做情绪板或竞品调研时主动找视觉参考。可以试试“给播客播放页出两版布局”或“对比跑步 App 如何展示每周进度”。智能体应说明设计取舍，并给出用到的参考链接。竞品现状仍需用一手资料核实。

有些客户端最初只看到技能名。如果客户端支持长期指令，可加入下面这句话。安装器会保留你原有的工作规则。

> 做 UI 设计、找设计灵感、做情绪板或竞品调研时，主动用 `$pinterest-research` 找参考，搜索只用公开或泛化的关键词。严格还原指定稿、纯修 Bug、只比价格或限定其他来源时跳过额外搜图。

**升级到 v1.1.2** 时，如果之前运行过 `./install.sh`，请使用[新版原生包里的安装脚本](#macos-和-linux-安装脚本)迁移技能。如果之前用 `pinrefs skill install` 安装，请先更新 CLI，再用原来的目标和选项重跑安装命令。

## 给本地智能体安装

先在智能体执行命令的环境中安装 Pinrefs。使用原生包时，解压后把 `pinrefs` 或 `pinrefs.exe` 所在目录加入 `PATH`，也可以直接用可执行文件的完整路径运行。通过 npm 安装需要 Node.js 20 或更新版本。 [Pinrefs v1.1.2 发布页](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2)

```sh
npm install -g pinrefs@1.1.2
pinrefs --version
```

在要使用 Skill 的项目目录打开终端。Pinrefs 自带技能文件，可离线安装。默认目标是 Codex，会在当前目录下写入 `.agents/skills/pinterest-research/SKILL.md`。

```sh
pinrefs skill list
pinrefs skill install
```

```text
pinrefs skill list [--json]
pinrefs skill install [TARGET...] [--global] [--dir <SKILLS_DIR>] [--dry-run] [--json]
```

- 可以从 `pinrefs skill list` 中选择一个或多个客户端 ID。加 `--global` 会写入当前用户主目录下的对应位置。用户目录为空的目标只支持项目级安装。
- 用 `--dir` 指定存放 `pinterest-research/` 的自定义父目录。该选项和客户端 ID、`--global` 互斥。
- 加 `--dry-run` 可以先查看目标路径，不写文件。两个命令都支持 `--json`，便于脚本读取。

```sh
pinrefs skill install codex claude-code --dry-run
pinrefs skill install claude-code --global
pinrefs skill install --dir .kiro/skills --dry-run --json
```

核对生成路径，在智能体中打开同一项目，再开始新对话。如果技能列表里还没出现，按客户端指引重新加载或重启会话。

### macOS 和 Linux 安装脚本

v1.1.2 的 `./install.sh` 和 `pinrefs skill install codex --global` 共用 `~/.agents/skills/pinterest-research` 下的同一份技能。安装成功后，脚本只移除旧版 Pinrefs 在 `~/.codex/skills` 或 `$CODEX_HOME/skills` 创建的技能软链接，保留其他文件和链接。

从 v1.1.1 或更早版本升级时，请解压[新版原生包](README.zh-CN.md#原生包与离线安装)，进入新版目录再运行 `./install.sh`。旧脚本仍会将技能装到 Codex 目录。

### 客户端路径

客户端表中的 80 项是安装目标，记录 Pinrefs 会写入的目录。客户端是否加载和执行 Skill 取决于应用、版本和工作区。 [Pinrefs 客户端表](../skills/clients.json) · [Vercel Skills 目标文档](https://github.com/vercel-labs/skills/blob/main/docs/agents.md)

| 目标示例 | 项目目录 | 用户目录 |
| --- | --- | --- |
| `codex`、`cursor`、`gemini-cli`、`github-copilot`、`opencode`、`qwen-code` 等共享路径目标 | `.agents/skills` | `~/.agents/skills` |
| `claude-code` | `.claude/skills` | `~/.claude/skills` |
| `vscode` | `.github/skills` | `~/.copilot/skills` |
| `antigravity` | `.agents/skills` | `~/.gemini/config/skills` |
| `kiro` | `.kiro/skills` | `~/.kiro/skills` |
| `openclaw` | `.agents/skills` | `~/.openclaw/skills` |
| `trae` 或 `trae-cn` | `.trae/skills` | 分别为 `~/.trae/skills` 和 `~/.trae-cn/skills` |

Codex 和 Claude Code 的默认发现目录不同。VS Code 中的 Copilot 可使用 `vscode` 目标，Copilot CLI 也能读取共享的 `.agents` 目录。 [Codex](https://learn.chatgpt.com/docs/build-skills#where-codex-loads-local-skills) · [Claude Code](https://code.claude.com/docs/en/skills#choose-where-skills-load) · [VS Code](https://code.visualstudio.com/docs/agents/reference/agent-skills-reference#skill-locations) · [Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills)

Antigravity IDE 用 `antigravity` 目标写入官方用户目录。Kiro CLI 3.7.1 起也读取共享的 `.agents` 目录。给 OpenClaw 安装项目技能时，在对应智能体的实际工作区运行命令。 [Antigravity](https://antigravity.google/docs/skills/) · [Kiro](https://kiro.dev/docs/cli/skills/) · [OpenClaw](https://docs.openclaw.ai/tools/skills#loading-order) · [TRAE 中国版](https://docs.trae.cn/ide_skills)

### 用 `npx skills` 安装

也可在目标项目中运行 Vercel Skills 安装器，从 GitHub 获取技能文件。加 `-g` 安装到用户目录，或用 `-a claude-code` 这类参数指定客户端。当前 `skills` 安装器需要 Node.js 22.20 或更新版本。执行工作流仍需单独安装 Pinrefs。 [Vercel Skills 命令手册](https://github.com/vercel-labs/skills/blob/main/docs/commands.md#skills-add) · [版本要求](https://github.com/vercel-labs/skills#quick-start)

```sh
npx skills add cy41/pinrefs-rs@v1.1.2 --skill pinterest-research
```

## 导入聊天应用

按应用的导入格式选择文件。导入菜单以应用版本和工作区设置为准。 [Pinrefs v1.1.2 发布页](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2)

| 文件 | 内容 |
| --- | --- |
| [SKILL.md](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SKILL.md) | 单独的 Skill 定义文件 |
| [pinterest-research.zip](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research.zip) | ZIP 内保留 `pinterest-research/` 目录，文件路径为 `pinterest-research/SKILL.md` |
| [pinterest-research-root.zip](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research-root.zip) | ZIP 根目录直接包含 `SKILL.md` |
| [pinrefs-instructions.txt](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-instructions.txt) | 可直接粘贴到对话中的纯文本说明 |

| 应用 | 导入入口与文件 |
| --- | --- |
| ChatGPT | 进入 **Plugins → Skills → Add**，可选择 **Upload from your computer** 尝试上传带目录的 ZIP，或选择 **Create with editor** 粘贴 `SKILL.md` 的内容。 [ChatGPT 帮助](https://help.openai.com/en/articles/20001066-skills-in-chatgpt) |
| Claude | 在 **Plugins → Add → Upload plugin** 选择带目录的 `pinterest-research.zip`。如果侧栏仍显示 **Customize**，走 **Customize → Skills → + → Create skill → Upload a skill**。需在设置中开启代码执行。 [Claude 帮助](https://support.claude.com/en/articles/12512180-use-skills-in-claude) · [ZIP 格式](https://support.claude.com/en/articles/12512198-how-to-create-custom-skills) |
| Gemini 应用 | 在 **Skills → Create → Upload** 选择 `SKILL.md` 或 `pinterest-research-root.zip`。 [Gemini 帮助](https://support.google.com/gemini/answer/18977944?hl=en) |
| Perplexity Computer | 在 **Plugins → Add custom** 中选择上传技能，使用 `SKILL.md` 或 `pinterest-research-root.zip`。 [Perplexity 帮助](https://www.perplexity.ai/help-center/en/articles/13914413-how-to-use-computer-skills) |
| Microsoft 365 Copilot Chat | 在 **Plugins → Add → Upload** 选择 `SKILL.md` 或 `pinterest-research-root.zip`。该功能需要 Copilot Premium。 [Microsoft Learn](https://learn.microsoft.com/en-us/plugins/build-copilot-chat-skills#upload-the-skill) |
| Kimi Work | 上传 `SKILL.md`，或向 Kimi 提供公开 [GitHub 技能目录](https://github.com/cy41/pinrefs-rs/tree/v1.1.2/skills/pinterest-research) 导入。 [Kimi 技能](https://www.kimi.com/features/skills) |

如果应用只提供聊天输入框，可以粘贴 `pinrefs-instructions.txt` 指导当前对话。要注册原生 Skill，请使用应用的技能导入器或编辑器。

### 导入后能做什么

云端对话运行在独立环境，默认看不到本机的 Pinrefs 或图集。实时搜索和下载需要在同一个环境中具备 Pinrefs、命令执行权限和网络访问。校验摘要或修复图集时，智能体还需要实际访问图集文件。

如果智能体无法运行 Pinrefs，可以先在本机操作，再按需提供 `hits.json`、`manifest.json` 或选中的图片。让智能体基于已提供的材料比较设计并注明 Pin 链接。只有实际完成取图或校验，才能报告操作结果。
