#!/bin/sh
# 安装包与源码共用入口。技能目录由 CLI 校验和更新。
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin/pinrefs"
skills="$HOME/.agents/skills"
skill="$skills/pinterest-research"
root="$HOME/.local/share/pinrefs-rs"
legacy="$HOME/pinrefs"
old_bin="$legacy/pinrefs"
old_skill="$legacy/skills/pinterest-research"
action=install
case "$#" in
    0) ;;
    1) case "$1" in --switch) action=switch ;; --rollback) action=rollback ;; *) echo 'Run ./install.sh [--switch | --rollback]' >&2; exit 2 ;; esac ;;
    *) exit 2 ;;
esac
fail() { echo "$1" >&2; exit 1; }
is_release() {
    # 只匹配脚本生成的 releases/<16 位版本摘要>/<文件名>。
    parent=${1%/*}
    id=${parent##*/}
    case "$id" in *[!0-9a-f]*) return 1 ;; esac
    [ "${#id}" -eq 16 ] && [ "$1" = "$root/releases/$id/$2" ]
}
require_switch() {
    [ "$action" != install ] || fail 'Found an existing Python installation. Run ./install.sh --switch to switch to Rust and keep rollback available.'
}
check_existing() {
    if [ -L "$1" ]; then
        target=$(readlink "$1")
        if is_release "$target" "$3"; then return; fi
        if [ "$target" = "$2" ]; then require_switch; return; fi
    fi
    if [ -e "$1" ] || [ -L "$1" ]; then fail "Refusing to replace an unmanaged file at $1"; fi
}
legacy_links() {
    # CODEX_HOME 只用于查找旧入口。保留手工安装的目录和其他链接。
    for home in "$HOME/.codex" "${CODEX_HOME:-$HOME/.codex}"; do
        link="$home/skills/pinterest-research"
        [ -L "$link" ] || continue
        if [ "$home/skills" -ef "$skills" ]; then continue; fi
        target=$(readlink "$link")
        if [ "$target" = "$old_skill" ]; then
            require_switch
        elif ! is_release "$target" pinterest-research; then
            continue
        fi
        if [ "$1" = remove ]; then unlink "$link"; fi
    done
}
check_paths() {
    check_existing "$bin" "$old_bin" pinrefs
    [ ! -L "$HOME/.agents" ] && [ ! -L "$skills" ] || fail "Refusing to follow a symbolic link to $skills"
    if [ -L "$skill" ]; then check_existing "$skill" "$old_skill" pinterest-research; fi
    legacy_links check
}
check_paths
mkdir -p "$HOME/.local/bin" "$root/releases"
if [ "$action" = rollback ]; then
    [ -x "$old_bin" ] && [ -f "$old_skill/SKILL.md" ] || fail 'No previous Python installation found. The current installation is unchanged.'
    "$old_bin" --help >/dev/null
    new_bin=$old_bin
else
    if [ -f ./pinrefs ]; then
        src=./pinrefs
    else
        if ! command -v cargo >/dev/null 2>&1; then
            PATH="$HOME/.cargo/bin:$PATH"
            export PATH
        fi
        cargo build --release --locked --target-dir target
        src=target/release/pinrefs
    fi
    "$src" --version
    version=$(cat "$src" skills/pinterest-research/SKILL.md skills/pinterest-research/agents/openai.yaml | shasum -a 256 | cut -c1-16)
    dest="$root/releases/$version"
    new_bin="$dest/pinrefs"
    new_skill="$dest/pinterest-research"
    if [ ! -d "$dest" ]; then
        stage=$(mktemp -d "$root/releases/.stage.XXXXXX")
        install -m 755 "$src" "$stage/pinrefs"
        cp -R skills/pinterest-research "$stage/"
        mv "$stage" "$dest"
    fi
    cmp "$src" "$new_bin"
    cmp skills/pinterest-research/SKILL.md "$new_skill/SKILL.md"
    cmp skills/pinterest-research/agents/openai.yaml "$new_skill/agents/openai.yaml"
    "$new_bin" --help >/dev/null
fi
replace_link() {
    scratch=$(mktemp -d "$(dirname "$2")/.pinrefs.XXXXXX") || return 1
    ln -s "$1" "$scratch/link" || return 1
    case "$(uname -s)" in
        Darwin) mv -fh "$scratch/link" "$2" || return 1 ;;
        *) mv -Tf "$scratch/link" "$2" || return 1 ;;
    esac
    rmdir "$scratch"
}
install_skill() {
    if [ "$action" = rollback ]; then
        ln -s "$old_skill" "$skill"
    else
        "$new_bin" skill install codex --global
    fi
}

# 编译可能耗时，切换前再次确认入口。普通更新交给 CLI 原子替换。
check_paths
previous=$(readlink "$bin" || true)
saved=
if [ "$action" = rollback ]; then
    mkdir -p "$skills"
    if [ -e "$skill" ] && [ ! -L "$skill" ]; then
        # 旧版本可能没有全局安装功能。只回退能由当前 CLI 校验的目录。
        is_release "$previous" pinrefs && [ -f "$skill/.pinrefs-skill.json" ] || fail "Cannot verify the installed skill at $skill"
        "$bin" skill install --dir "$skills" --dry-run >/dev/null
    fi
fi
# Python 使用链接，Rust 使用带安装记录的目录。仅切换类型时暂存旧入口。
if [ -L "$skill" ] || { [ "$action" = rollback ] && [ -e "$skill" ]; }; then
    saved=$(mktemp -d "$skills/.pinrefs.XXXXXX")
    mv "$skill" "$saved/previous"
fi
if ! replace_link "$new_bin" "$bin" || ! install_skill; then
    if [ "$(readlink "$bin" || true)" = "$new_bin" ]; then
        if [ -n "$previous" ]; then replace_link "$previous" "$bin"; else unlink "$bin"; fi
    fi
    if [ -n "$saved" ]; then
        if [ -e "$skill" ] || [ -L "$skill" ]; then fail "Previous skill preserved at $saved/previous"; fi
        mv "$saved/previous" "$skill"
        rmdir "$saved"
    fi
    fail 'Installation failed. Restored the previous installation.'
fi
if [ -n "$saved" ]; then rm -r "$saved"; fi
legacy_links remove
echo "Installed $bin"
if [ "$action" = rollback ]; then echo "Installed $skill"; fi
