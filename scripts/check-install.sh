#!/bin/sh
# 在隔离的用户目录测试原生脚本和 CLI 共用同一份技能。
set -eu
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R target/release/pinrefs install.sh skills "$stage/"
cd "$stage"
# macOS 的临时路径可能经过 /var 软链接，CLI 只接受真实目录。
stage=$(pwd -P)
use_home() {
    export HOME="$stage/home with space/$1"
    unset CODEX_HOME
    bin="$HOME/.local/bin/pinrefs"
    skill="$HOME/.agents/skills/pinterest-research"
    old="$HOME/.codex/skills/pinterest-research"
}
assert_shared() {
    cmp "$bin" ./pinrefs
    cmp "$skill/SKILL.md" skills/pinterest-research/SKILL.md
    cmp "$skill/agents/openai.yaml" skills/pinterest-research/agents/openai.yaml
    "$bin" skill install codex --global --dry-run --json | grep -q '"status": "unchanged"'
    test ! -e "$old"
    test ! -L "$old"
}

use_home fresh
./install.sh
test ! -e "$HOME/.codex"
assert_shared
./install.sh
"$bin" --version
assert_shared
if ./install.sh --rollback; then exit 1; fi
assert_shared

# 旧版脚本的链接和 CLI 先装的目录可能同时存在。
use_home upgrade
export CODEX_HOME="$HOME/custom codex"
./pinrefs skill install codex --global
release="$HOME/.local/share/pinrefs-rs/releases/0123456789abcdef"
mkdir -p "$release" "$HOME/.local/bin" "$HOME/.codex/skills" "$CODEX_HOME/skills"
cp /usr/bin/true "$release/pinrefs"
cp -R skills/pinterest-research "$release/"
ln -s "$release/pinrefs" "$bin"
ln -s "$release/pinterest-research" "$old"
custom="$CODEX_HOME/skills/pinterest-research"
ln -s "$release/pinterest-research" "$custom"
echo edited > "$skill/SKILL.md"
if ./install.sh; then exit 1; fi
test "$(cat "$skill/SKILL.md")" = edited
test "$(readlink "$bin")" = "$release/pinrefs"
test -L "$old"
test -L "$custom"
cp skills/pinterest-research/SKILL.md "$skill/SKILL.md"
./install.sh
assert_shared
test ! -L "$custom"
test -f "$release/pinterest-research/SKILL.md"

use_home unmanaged
export CODEX_HOME="$HOME/custom codex"
mkdir -p "$old" "$CODEX_HOME/skills" "$HOME/private" "$skill"
echo unrelated > "$old/SKILL.md"
ln -s "$HOME/private" "$CODEX_HOME/skills/pinterest-research"
echo mine > "$skill/SKILL.md"
if ./install.sh; then exit 1; fi
test ! -L "$bin"
test "$(cat "$skill/SKILL.md")" = mine
mv "$skill" "$HOME/private/backup"
./install.sh
test "$(cat "$old/SKILL.md")" = unrelated
test "$(readlink "$CODEX_HOME/skills/pinterest-research")" = "$HOME/private"
test -f "$skill/.pinrefs-skill.json"

use_home python
mkdir -p "$HOME/.local/bin" "$HOME/.codex/skills"
mkdir -p "$HOME/pinrefs/skills/pinterest-research"
cp /usr/bin/true "$HOME/pinrefs/pinrefs"
echo old > "$HOME/pinrefs/skills/pinterest-research/SKILL.md"
ln -s "$HOME/pinrefs/pinrefs" "$bin"
ln -s "$HOME/pinrefs/skills/pinterest-research" "$old"
if ./install.sh; then exit 1; fi
./install.sh --switch
assert_shared
echo edited > "$skill/agents/openai.yaml"
if ./install.sh --rollback; then exit 1; fi
cmp "$bin" ./pinrefs
test "$(cat "$skill/agents/openai.yaml")" = edited
cp skills/pinterest-research/agents/openai.yaml "$skill/agents/openai.yaml"
./install.sh --rollback
test "$(readlink "$bin")" = "$HOME/pinrefs/pinrefs"
test "$(cat "$skill/SKILL.md")" = old
test ! -L "$old"
./install.sh --switch
assert_shared
./install.sh --rollback
unlink "$bin"
echo unrelated > "$bin"
if ./install.sh --switch; then exit 1; fi
test "$(cat "$bin")" = unrelated
test "$(cat "$skill/SKILL.md")" = old
echo 'Shared installation, migration, conflict handling, switching and rollback passed'
