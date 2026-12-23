# Building and distributing Pinrefs

[Home](../README.md) · [Contributing](../CONTRIBUTING.md)

## Release downloads

[Pinrefs 1.1.0](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.0) is distributed through GitHub Releases. It includes five native archives, six npm tarballs, four skill downloads and `SHA256SUMS`. The [npm launcher](https://www.npmjs.com/package/pinrefs) installs the platform package automatically. The steps below are for offline installs.

| Platform | Native archive | npm platform tarball |
| --- | --- | --- |
| Apple Silicon | macOS ARM64 `.tar.gz` | `pinrefs-darwin-arm64-1.1.0.tgz` |
| Intel Mac | macOS x86-64 `.tar.gz` | `pinrefs-darwin-x64-1.1.0.tgz` |
| Linux x86-64 (glibc) | Linux x86-64 `.tar.gz` | `pinrefs-linux-x64-1.1.0.tgz` |
| Linux ARM64 (glibc) | Linux ARM64 `.tar.gz` | `pinrefs-linux-arm64-1.1.0.tgz` |
| Windows x64 | Windows x64 `.zip` | `pinrefs-win32-x64-1.1.0.tgz` |

Compare your download against its entry in `SHA256SUMS`. Compute the hash with `shasum -a 256` on macOS, `sha256sum` on Linux, or `Get-FileHash -Algorithm SHA256` in PowerShell.

Open a terminal in the extracted directory and run `./pinrefs --version` on macOS or Linux, or `.\pinrefs.exe --version` in PowerShell. The macOS and Linux archives include `./install.sh` for installing the CLI and Codex skill. Native archives run without Node.js or a Rust toolchain.

For npm, use Node.js 20 or later. Download `pinrefs-1.1.0.tgz` and exactly one matching platform tarball. Run the following in a dedicated directory containing both tarballs, substituting the platform filename when needed.

```sh
npm install --offline --ignore-scripts --no-audit --no-fund ./pinrefs-1.1.0.tgz ./pinrefs-darwin-arm64-1.1.0.tgz
npx --no-install pinrefs --version
```

## Build and test locally

```sh
cargo fetch --locked
node scripts/notices.cjs --check
python3 scripts/package-skills.py
npm test
```

`npm test` builds the release executable, writes the CLI and host platform tarballs to `target/npm/`, and tests an offline installation into a temporary directory. The CLI package declares exact-version optional dependencies for all five platforms. Its launcher checks the platform package version, runs the native executable, and passes through standard input, output, and exit status. Keep optional dependencies enabled during installation.

If you have a prebuilt executable, pass its path to the staging script and test the resulting host packages.

```sh
node scripts/stage-npm.cjs ./target/release/pinrefs
node scripts/check-npm.cjs
```

Use `pinrefs.exe` for the Windows executable path. On macOS and Linux, these additional checks exercise installation by package name, native installation, and native packaging.

```sh
node scripts/check-registry.cjs
./scripts/check-install.sh
./scripts/package.sh
```

The registry check uses a temporary npm prefix and serves the built packages on localhost. `package.sh` writes the native tarball to `target/`. On Windows, run `pwsh -File scripts/package-windows.ps1` after building the release executable to create and test the portable ZIP.

## Prepare a GitHub release

1. Keep `Cargo.toml`, `package.json`, and the platform package versions in sync. Build with `Cargo.lock` and regenerate the third-party notices if dependencies change.
2. Check all five platform jobs in [GitHub Actions](https://github.com/cy41/pinrefs-rs/actions). Collect the archives and tarballs built from the tagged commit. Keep one shared npm CLI tarball and the five host-specific platform tarballs.
3. Inspect the archives for the executable, license, and third-party notices. On Windows, confirm the ZIP contains `pinrefs.exe`. Smoke-test the installed command with `--version` and `--help` on each supported platform.
4. Generate `SHA256SUMS` over the exact files being uploaded. Confirm the release tag, release notes, installation links, and checksums before publishing the GitHub Release.

The Linux x64 CI job builds both ZIP layouts, the standalone Markdown skill and the text instructions from one source. Python 3 is only used to prepare these release assets. Publish the five native npm packages before the launcher, then verify the public registry installation in a clean prefix.

CI builds and tests release candidates with read-only repository permissions. Publication is a separate release step.

### Public npm packages

Keep the GitHub tarballs in `target/npm/` together for offline installation. For the public registry, run the following against each tested build. Publish the platform packages first and the launcher once.

```sh
node scripts/stage-npm.cjs --registry
```

Registry tarballs are written to `target/npm-registry/`. To stage a Windows build on a different host, pass the path to the verified executable followed by `win32 x64 --registry`. The Windows registry package is `pinrefs-windows-x64`. The launcher uses an npm alias so Node still resolves `pinrefs-win32-x64`. The Windows executable and its OS and CPU restrictions are identical in both distributions.

Check the public version and tarball integrity for each package. A temporary `0.0.0-stage` version does not confirm availability. Test `npm install -g pinrefs` with an empty prefix and cache. Use the two original GitHub tarballs for offline installs. Mixing registry and offline tarballs can leave the Windows alias unresolved.
