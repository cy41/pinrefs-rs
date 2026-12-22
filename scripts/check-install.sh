#!/bin/sh
# 在与开发环境隔离的临时目录测试全新安装、冲突、切换及回退。
set -eu
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R target/release/pinrefs install.sh skills "$stage/"
cd "$stage"
export HOME="$stage/home with space"
export CODEX_HOME="$HOME/.codex"
bin="$HOME/.local/bin/pinrefs"
skill="$CODEX_HOME/skills/pinterest-research"
./install.sh
./install.sh
"$bin" --version
cmp "$skill/SKILL.md" skills/pinterest-research/SKILL.md
if ./install.sh --rollback; then exit 1; fi
unlink "$bin"
unlink "$skill"
mkdir -p "$HOME/pinrefs/skills/pinterest-research"
cp /usr/bin/true "$HOME/pinrefs/pinrefs"
echo old > "$HOME/pinrefs/skills/pinterest-research/SKILL.md"
ln -s "$HOME/pinrefs/pinrefs" "$bin"
ln -s "$HOME/pinrefs/skills/pinterest-research" "$skill"
if ./install.sh; then exit 1; fi
./install.sh --switch
cmp "$bin" ./pinrefs
cmp "$skill/SKILL.md" skills/pinterest-research/SKILL.md
./install.sh --rollback
test "$(readlink "$bin")" = "$HOME/pinrefs/pinrefs"
test "$(cat "$skill/SKILL.md")" = old
unlink "$bin"
echo unrelated > "$bin"
if ./install.sh --switch; then exit 1; fi
test "$(cat "$bin")" = unrelated
test "$(cat "$skill/SKILL.md")" = old
echo 'Installation, repeated installation, conflict handling, switching and rollback passed'
