![Pinrefs · 离线收藏 Pinterest 设计参考](banner.svg)

[![npm 最新稳定版](https://img.shields.io/npm/v/pinrefs?style=flat&logo=npm&logoColor=white&labelColor=cb3837&color=25241f)](https://www.npmjs.com/package/pinrefs) [![主分支测试状态](https://img.shields.io/github/actions/workflow/status/cy41/pinrefs-rs/check.yml?branch=main&style=flat&label=CI&logo=githubactions&logoColor=white&labelColor=25241f&color=197358)](https://github.com/cy41/pinrefs-rs/actions/workflows/check.yml) [![AI 技能安装指南](badges/skills.svg)](skills.zh-CN.md) [![macOS · Linux · Windows](badges/platforms.svg)](#原生包与离线安装) [![MIT 许可](badges/license.svg)](../LICENSE)

[English](../README.md) · **简体中文** · [下载 v1.1.2](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2) · [常用命令](#常用命令) · [AI 用例](#让-ai-帮忙) · [命令手册](cli.zh-CN.md)

**Pinrefs** 把 Pinterest 公开搜索、画板或单条 Pin 整理成离线图集。每张图都保留尺寸和出处，相同内容只存一份。原生版不依赖 Python、Node.js、浏览器插件或登录账号。

```sh
pinrefs search "Swiss poster design" -n 10 --download -o ./posters
```

打开 `posters/index.html`。可以按方向筛选，点图放大，按 ← 和 → 翻页，Esc 关闭。下面的截图用 10 张项目原创海报演示，实际搜索结果会变化。

![Paper Studies 离线图集实拍](gallery.png)

## 高清图与动效

在 `pinrefs search --help` 列出 `--media` 的版本中，可以按短边像素筛选原图，或单独收集动图和视频。

```sh
pinrefs search "Swiss poster design" --media image --min-side 1080 --download -o ./hires
pinrefs search "UI interaction animation" --media motion --download -o ./motion
```

`--media all` 混合收集各类素材，`video` 只选视频，`animation` 只选动图。放大后点图可按原尺寸查看，视频点开静音播放。详见[格式与限制](cli.zh-CN.md#高清图动图与视频)。

## 安装

已安装 Node.js 20 或更高版本时，从 [npm](https://www.npmjs.com/package/pinrefs) 安装命令。下面的例子在当前项目为 Codex 和 Claude Code 添加 Skill。

```sh
npm install -g pinrefs
pinrefs --version
pinrefs skill install codex claude-code
```

### 原生包与离线安装

从 [GitHub Release](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2) 选择对应电脑的安装包。可先核对 [SHA-256](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SHA256SUMS)。

| 设备 | 下载 |
| --- | --- |
| macOS | [Apple 芯片](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-aarch64-apple-darwin.tar.gz) · [Intel](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-apple-darwin.tar.gz) |
| Linux（glibc） | [x64](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-unknown-linux-gnu.tar.gz) · [ARM64](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-aarch64-unknown-linux-gnu.tar.gz) |
| Windows | [x64 ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-x86_64-pc-windows-msvc.zip) |

**macOS 和 Linux** 解压后进入目录，运行 `./install.sh`。脚本将 CLI 安装到 `~/.local/bin/pinrefs`，将 [Codex Skill](skills.zh-CN.md#macos-和-linux-安装脚本) 安装到 `~/.agents/skills/pinterest-research`。请确保 `~/.local/bin` 已加入 `PATH`。macOS 构建未做 Apple 公证。

**Windows** 解压后在 PowerShell 中运行 `.\pinrefs.exe --version`。将下文的 `pinrefs` 换成 `.\pinrefs.exe`，或将所在目录加入 Path。Windows 版未签名。

**npm 离线安装** 需要 Node.js 20 或以上。下载并解压 [npm 离线包](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-npm-offline.zip)，在解压目录中打开终端。压缩包内有 6 个文件，只需安装主包和本机对应的平台包。

以下示例适用于 Apple 芯片 Mac，其他平台将 `darwin-arm64` 替换为 `darwin-x64`、`linux-x64`、`linux-arm64` 或 `win32-x64`。

```sh
npm install -g --offline --ignore-scripts --no-audit --no-fund ./pinrefs-1.1.2.tgz ./pinrefs-darwin-arm64-1.1.2.tgz
pinrefs --version
```

**源码安装** 需要 Rust 1.89 或更新版本。

```sh
git clone --branch v1.1.2 --depth 1 https://github.com/cy41/pinrefs-rs.git
cd pinrefs-rs
cargo install --locked --path .
```

## 常用命令

| 命令 | 示例 | 用途 |
| --- | --- | --- |
| `search` | `pinrefs search "iPhone 引导页" -n 8` | 先预览，不保存图片 |
| `save` | `pinrefs save hits.json --pick 2,1,5 -o ./refs` | 按指定顺序保存 |
| `list` | `pinrefs list ./refs` | 离线读取标题、尺寸和出处 |
| `verify` | `pinrefs verify ./refs` | 离线核对文件长度、格式、尺寸和摘要 |
| `skill list` | `pinrefs skill list --json` | 列出客户端标识和安装路径 |
| `skill install` | `pinrefs skill install cursor claude-code --global` | 在用户级目录安装 Skill |
| `resume` | `pinrefs resume ./refs` | 复用有效文件，补齐缺失和损坏项并重建页面 |

搜索排序可能变化，用同一份 JSON 选图更稳。下例假设预览至少包含 5 条，编号从 1 开始。

```sh
pinrefs search "iPhone onboarding" -n 12 --json > hits.json
pinrefs save hits.json --pick 2,1,5 --title "首次使用" -o ./refs
pinrefs list ./refs
pinrefs verify ./refs
```

下载中断后运行 `pinrefs resume ./refs`。移动图集时请一起保留 `index.html`、`images/` 和 `manifest.json`。

也可直接传入公开画板、单条 Pin 或搜索页的完整链接。

```sh
pinrefs search "https://www.pinterest.com/panora_watch/uiux/" -n 6
pinrefs search "https://www.pinterest.com/pin/177962622755068364/" --download -o ./single
pinrefs search "https://www.pinterest.com/search/pins/?q=editorial%20design" -n 4
```

## 让 AI 帮忙

装好 Skill 后，可以直接说“给播客播放页出两版布局”或“对比跑步 App 如何展示每周进度”。支持自动选择 Skill 的助手能在设计界面、找灵感、做情绪板或竞品调研时主动查找公开视觉参考，无需点名 Pinterest。Skill 会提醒助手附上参考链接，用一手资料核实竞品现状。

实时搜索需要助手能运行 CLI。网页聊天也能根据上传的图片、预览或清单完成分析。上传 Skill 本身不会给网页应用授予本机访问权限。

```sh
pinrefs skill list
pinrefs skill install codex claude-code cursor gemini-cli github-copilot --dry-run
pinrefs skill install codex claude-code cursor gemini-cli github-copilot
```

内置 80 个安装目标。相同目录只安装一次，若发现本地编辑会保留文件。加 `--global` 可安装到用户目录。安装后新建对话。

- Claude、Claude Desktop 和 Cowork 可导入[带目录的 ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research.zip)。
- Gemini、Microsoft 365 Copilot Chat 和 Perplexity Computer 可导入[单文件](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SKILL.md)或[根目录 ZIP](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinterest-research-root.zip)。
- ChatGPT、Kimi Work 及其他聊天应用见[分平台指南](skills.zh-CN.md)。没有 Skill 入口时可粘贴[纯文本指令](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-instructions.txt)。

**没有终端时**

> 我上传了一份清单和三张截图。根据文件名和画面信息做匹配，给出来源链接和一条布局观察。无法确认的请标记，别把清单里没看到的图片当成已经检查过。

**比较不同引导方式**

> 用 Pinrefs 收集最多 10 张记账 App 引导页，保存到 ./onboarding。打开实际图片，挑出 3 种引导用户完成第一步的方式。用表格列出文件名、Pin 链接、首个操作和各自的取舍。看不清的内容请标明。

**把已有候选整理成情绪板**

> 读取当前目录的 hits.json，依次选第 2、1、5 条，标题叫「留白与字体」。保存到 ./type-study 后验图，给我图集路径、去重数量和来源链接。遇到编号不存在先告诉我，别重新搜索。

**交付前修复缺图**

> 用 Pinrefs 检查 ./refs。发现缺图或文件损坏时续传一次，再校验。遇到限流就停。告诉我复用了几张、下载了几张、哪些摘要有变化、还缺什么。保留无关文件。

脚本可追加 `--json`。退出码 0 表示成功，5 时从标准输出查看 `invalid`、`pending`、`failed`，2 和 4 时从标准错误查看原因。详见 [命令手册](cli.zh-CN.md)。

## 使用范围

仅限访客可见内容，搜索和画板最多读取首批 50 条。部分访客链接无法单独打开，可以直接从预览 JSON 选图。未指定媒体类型时，视频仍保存静态封面。项目独立于 Pinterest。请尊重访问限制与作者权利，Pin 链接和账号名本身无法证明作者或授权。

[贡献指南](../CONTRIBUTING.md) · [安全反馈](../SECURITY.md) · [MIT 许可](../LICENSE) · [第三方声明](../THIRD_PARTY_NOTICES.txt)
