#!/bin/sh
set -eu
export COPYFILE_DISABLE=1
cd "$(dirname "$0")/.."
cargo build --release --locked --target-dir target
version=$(target/release/pinrefs --version | cut -d' ' -f2)
host=$(rustc -vV | sed -n 's/^host: //p')
name="pinrefs-$version-$host"
stage=$(mktemp -d target/pack.XXXXXX)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/$name"
cp -R target/release/pinrefs install.sh skills README.md LICENSE THIRD_PARTY_NOTICES.txt docs CONTRIBUTING.md SECURITY.md "$stage/$name/"
tar -czf "target/$name.tar.gz" -C "$stage" "$name"
shasum -a 256 "target/$name.tar.gz"
