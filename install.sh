#!/bin/sh
# 安装包与源码共用入口。只切换由本工具管理的链接。
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin/pinrefs"
skills="${CODEX_HOME:-$HOME/.codex}/skills"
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
check_existing() {
    if [ -L "$1" ]; then
        target=$(readlink "$1")
        case "$target" in
            "$root"/releases/*/"$3") return ;;
            "$2") [ "$action" != install ] || fail 'Found an existing Python installation. Run ./install.sh --switch to switch to Rust and keep rollback available.'; return ;;
        esac
    fi
    if [ -e "$1" ] || [ -L "$1" ]; then fail "Refusing to replace an unmanaged file at $1"; fi
}
check_existing "$bin" "$old_bin" pinrefs
check_existing "$skill" "$old_skill" pinterest-research
mkdir -p "$HOME/.local/bin" "$skills" "$root/releases"
if [ "$action" = rollback ]; then
    [ -x "$old_bin" ] && [ -f "$old_skill/SKILL.md" ] || fail 'No previous Python installation found. The current installation is unchanged.'
    "$old_bin" --help >/dev/null
    new_bin=$old_bin
    new_skill=$old_skill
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
# 编译可能耗时，切换前再次确认两个入口仍属于本工具。
check_existing "$bin" "$old_bin" pinrefs
check_existing "$skill" "$old_skill" pinterest-research
previous=$(readlink "$bin" || true)
replace_link "$new_bin" "$bin"
if ! replace_link "$new_skill" "$skill"; then
    if [ -n "$previous" ]; then replace_link "$previous" "$bin"; else unlink "$bin"; fi
    fail 'Skill installation failed. Restored the previous command.'
fi
echo "Installed $bin"
echo "Installed $skill"
