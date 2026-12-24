# Pinrefs 命令手册

[首页](../README.md) · [English command reference](cli.md) · [构建与分发](releasing.md)

## 找图

```sh
pinrefs search 'editorial design' -n 8
pinrefs search 'https://www.pinterest.com/search/pins/?q=editorial%20design' --json
pinrefs search 'https://www.pinterest.com/panora_watch/uiux/' -n 4 --download -o ./boards
pinrefs search 'https://www.pinterest.com/pin/177962622755068364/' --download
```

关键词最长 300 个字符。关键词、搜索链接和公开画板共用一个请求和展示上限，`-n` 或 `--limit` 默认 12 条，可设为 1 至 50。比如 `-n 3` 只向 Pinterest 请求一批 3 条，最多展示 3 条。过滤推广内容、非 Pin 和不符合条件的素材后，预览的 `count` 等于实际展示的条数，不额外翻页补齐。单条 Pin 按 ID 匹配，不混入推荐。请输入完整 HTTPS 链接，暂不处理短链或登录后可见数据。

预览不会写入图集。`--download` 会保存并生成页面。`-o` 指向空目录或同一份选图的已有目录。未指定时在 `PINREFS_HOME` 或 `~/.local/share/pinrefs` 下按标题和选图摘要建目录。保留 JSON 内的 `path`，也可显式指定路径来管理项目。

## 高清图、动图与视频

```sh
pinrefs search 'Swiss typography poster design' --media image --min-side 1080 -n 12 --download -o ./posters
pinrefs search 'mobile UI interaction animation' --media motion -n 6 --download -o ./motion
pinrefs search 'loading animation gif' --media animation --json > animations.json
```

`--min-side` 指短边的最低像素数，横图和竖图都适用。只取 Pinterest 明确给出的原文件，不放大、不重编码。像素数无法保证源图对焦清晰。打开图集后，点图片可在适合窗口和 100% 原尺寸之间切换。

| `--media` | 选取内容 |
| --- | --- |
| 省略 | 保留原有行为，取原图，视频取封面 |
| `all` | 原图、动图和视频。视频无可用来源时可保留标注为 `video_cover` 的封面 |
| `image` | 静态图片，排除已知动图和视频封面 |
| `animation` | 原始 GIF 和标为动画的图片 |
| `video` | 可直接保存的 MP4 视频 |
| `motion` | 动图与视频。与 `video` 一样排除静态封面 |

筛选在当前批次内进行，可能少于 `-n`，无匹配时明确报错。搜索预览按平台标记识别动图，实际保存时检查帧数。未标注的动态 WebP 或 APNG 可在下载后识别。用视频模式搜索时会读取公开播放列表，比较 MP4 和可用的 HLS 视频画幅，按实际播放尺寸筛选。支持 H.264 MP4 直链和指向单个完整 MP4 的未加密 HLS 点播清单。独立音轨、多文件分段、直播和加密流不在范围内。点视频卡片可静音起播，切换或关闭即停止。

`save` 按预览中的地址保存。旧版预览、旧清单或导入数据如果只记录了封面，需要用新选项重新检索并保存到新目录。

## 选择与导入

```sh
pinrefs search 'packaging' -n 12 --json > hits.json
pinrefs save hits.json --pick 2,6,1 --title '包装' -o ./packaging --json
pinrefs search 'portrait' -n 4 --json | pinrefs save - --pick 1,3 -o ./portraits
```

`--pick` 按从 1 开始的序号选图，保留指定顺序，不能重复或越界。可在预览的 `items` 中添加 `caption` 作为图注。保留 `id` 字符串、`title` 和原图地址，部分 `e1_` 访客 ID 无法通过单条链接重新打开。

`save` 支持本工具的 JSON 及单个来源的 pinterest-dl 结果，最多 100 条、4 MiB。上游输入中的本地文件路径和摘要不会被采信。每个目录只保存一份选图，标题、内容或顺序变化时另选目录。已有 `pinrefs/1` 图集用路径读取，无需迁移。

## 校验和恢复

| 命令 | 是否联网 | 行为 |
| --- | --- | --- |
| `pinrefs list ./refs` | 否 | 只读清单，不检查媒体文件是否存在 |
| `pinrefs verify ./refs` | 否 | 核对本地文件、长度、格式、尺寸与 SHA-256 |
| `pinrefs resume ./refs` | 缺文件或损坏时 | 复用已核验的文件，继续下载并重建 HTML |

支持 JPEG、PNG、GIF 和 WebP。单图不超过 32 MiB 和 6000 万像素。GIF、动态 WebP 和 APNG 逐帧解码，最多 4096 帧、累计 10 亿像素。多帧图写入 `frames`。单个 MP4 最多 128 MiB，检查容器、视频轨尺寸和样本边界，不逐帧解码视频。单文件 HLS 还核对清单声明的 `expected_bytes`。校验并行度按本机 CPU 和文件大小调整，上限 4。下载依次进行，遇到 401、403 或 429 停止后续网络请求，请勿循环重试。

下载使用独占写锁，每成功一项就原子替换清单。若在第一次写入清单前中断，重跑原 `save`。已生成清单时使用 `resume`。远端重新编码后，若尺寸不变且校验通过，文件按新摘要另存并更新清单，`changed` 记录变化。若需要严格保全历史内容，先备份图集再执行修复。

## 脚本接口

`--json` 使成功结果和部分结果写到标准输出，错误对象写到标准错误。序号从 1 开始。输出中的 `gallery` 和 `manifest` 是绝对路径，清单中的 `file` 相对于图集目录。

| 退出码 | 含义 | 脚本处理 |
| --- | --- | --- |
| 0 | 成功 | 读取标准输出 |
| 2 | 参数或数据错误 | 更正输入 |
| 4 | 请求或文件操作失败 | 读取标准错误，检查网络、权限或磁盘 |
| 5 | 图集尚未完整 | 读取标准输出中的 `invalid`、`pending` 和可选的 `failed` |

`planned` 为计划条目，`count` 为当前有效条目，`unique_count` 按文件摘要去重。`downloaded` 为本次成功下载数，`cached` 包含同一素材在本次处理中复用的记录。`pin_url` 指向 Pin 页面，`link` 是可能存在的站外链接，`pinner` 仅表示账号。

## 切换安装

在 macOS 和 Linux 上，仓库里的 `./install.sh` 将 CLI 安装到 `~/.local/bin/pinrefs`，将 Skill 安装到 `~/.agents/skills/pinterest-research`，与 `pinrefs skill install codex --global` 共用同一份技能。升级和旧版原生包的用法见[多端安装说明](skills.zh-CN.md#macos-和-linux-安装脚本)。

```sh
./install.sh              # 新装或升级 Rust 版
./install.sh --switch     # 从 ~/pinrefs 切换到 Rust 版
./install.sh --rollback   # 旧安装仍在时恢复原命令与 Skill
```

版本文件位于 `~/.local/share/pinrefs-rs/releases`。npm 和 Cargo 安装只注册命令。不要把多个版本放在 PATH 的同一优先级上，可用 `command -v pinrefs` 检查实际命令。

## 安装 Skill

```sh
pinrefs skill list --json
pinrefs skill install codex claude-code --dry-run
pinrefs skill install claude-code --global
pinrefs skill install --dir ./custom/skills
```

默认安装到当前项目的 Codex 目录。自定义目录指 `pinterest-research` 的上级目录，不能同时指定客户端或 `--global`。详见[多端安装说明](skills.zh-CN.md)。
