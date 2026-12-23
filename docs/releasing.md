# Building and distributing Pinrefs

[Home](../README.md) · [Contributing](../CONTRIBUTING.md)

## Release downloads

[Pinrefs 1.1.2](https://github.com/cy41/pinrefs-rs/releases/tag/v1.1.2) includes five native archives, one offline npm ZIP, four skill downloads and [`SHA256SUMS`](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/SHA256SUMS). The [npm launcher](https://www.npmjs.com/package/pinrefs) installs the platform package automatically. The steps below are for offline installs.

| Platform | Native archive | npm platform tarball |
| --- | --- | --- |
| Apple Silicon | macOS ARM64 `.tar.gz` | `pinrefs-darwin-arm64-1.1.2.tgz` |
| Intel Mac | macOS x86-64 `.tar.gz` | `pinrefs-darwin-x64-1.1.2.tgz` |
| Linux x86-64 (glibc) | Linux x86-64 `.tar.gz` | `pinrefs-linux-x64-1.1.2.tgz` |
| Linux ARM64 (glibc) | Linux ARM64 `.tar.gz` | `pinrefs-linux-arm64-1.1.2.tgz` |
| Windows x64 | Windows x64 `.zip` | `pinrefs-win32-x64-1.1.2.tgz` |

Compare your download against its entry in `SHA256SUMS`. Compute the hash with `shasum -a 256` on macOS, `sha256sum` on Linux, or `Get-FileHash -Algorithm SHA256` in PowerShell.

Open a terminal in the extracted directory and run `./pinrefs --version` on macOS or Linux, or `.\pinrefs.exe --version` in PowerShell. Native archives run without Node.js or a Rust toolchain.

On macOS and Linux, run `./install.sh` from the extracted folder to install the CLI at `~/.local/bin/pinrefs` and the [Codex skill](skills.md#native-installer-on-macos-and-linux) at `~/.agents/skills/pinterest-research`. Add `~/.local/bin` to your `PATH`.

For npm, use Node.js 20 or later. Download the [offline npm bundle](https://github.com/cy41/pinrefs-rs/releases/download/v1.1.2/pinrefs-1.1.2-npm-offline.zip), verify the ZIP against `SHA256SUMS`, then extract it. From the extracted directory, install `pinrefs-1.1.2.tgz` and exactly one platform tarball from the table above. This example is for Apple silicon.

```sh
npm install --offline --ignore-scripts --no-audit --no-fund ./pinrefs-1.1.2.tgz ./pinrefs-darwin-arm64-1.1.2.tgz
npx --no-install pinrefs --version
```

## Build and test locally

```sh
cargo fetch --locked
node scripts/notices.cjs --check
python3 scripts/package-skills.py
python3 tests/test_offline.py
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
2. Check all five platform jobs in [GitHub Actions](https://github.com/cy41/pinrefs-rs/actions). Collect the archives and tarballs built from the tagged commit. Keep the shared launcher and all five platform tarballs from `npm/` separate from the public registry builds in `npm-registry/`.
3. Inspect the archives for the executable, license, and third-party notices. On Windows, confirm the ZIP contains `pinrefs.exe`. Smoke-test the installed command with `--version` and `--help` on each supported platform.
4. Put the six offline tarballs in `target/offline/`. Run `python3 scripts/package-offline.py target/offline target/release-assets` to create `pinrefs-X.Y.Z-npm-offline.zip`. Test an offline installation from the extracted ZIP.
5. Generate `SHA256SUMS` for the five native archives, the offline ZIP and the four skill downloads. Upload those ten files and `SHA256SUMS` to a draft release. Confirm the tag, release notes, installation links and checksums before publishing.

The Linux x64 CI job builds both ZIP layouts, the standalone Markdown skill and the text instructions from one source. Python 3 is only used to prepare these release assets. Publish the five native npm packages before the launcher, then verify the public registry installation in a clean prefix.

## Publish to npm

[Release to npm](../.github/workflows/release.yml) uses [npm trusted publishing](https://docs.npmjs.com/trusted-publishers/) for the launcher and five platform packages. Only its publication job requests an OIDC identity. Keep the trusted publisher set to `cy41/pinrefs-rs`, workflow `release.yml`, with direct publish permission on each package. No npm token is required.

| Trigger | Result |
| --- | --- |
| Pull request or push to `main` | Run checks only |
| Run **Release to npm** on `main`, leave **candidate** empty | Build and rehearse all six tarballs offline |
| Run **Release to npm** on `main` with a newer `X.Y.Z-rc.N` | Publish to `next`. Keep `latest` unchanged |
| Push a stable `vX.Y.Z` tag on a commit already in `main` | Publish to `latest` if the source version matches the tag |

To rehearse, run `gh workflow run release.yml --ref main`. Passing `-f candidate=X.Y.Z-rc.N` with a real version makes a **public** npm release. Candidate builds change the Rust and npm versions only in their temporary checkouts. They leave repository files, Git tags and GitHub Releases untouched.

Before tagging a stable release, update the Rust manifest and lockfile, the npm version and all five optional dependencies. Merge the changes into `main` and wait for checks to pass. Pushing the matching version tag starts publication automatically. Create the GitHub Release separately.

The publication job checks tarball contents, publishes the five native packages and verifies their SHA-512 digests before releasing the launcher. A separate job installs from the public registry without credentials. If a network failure interrupts publication, rerun **failed jobs** on the original run to reuse the same artifacts. A retry will skip an existing version only if its integrity and distribution tag match. If the bytes differ, stop and investigate before choosing a new version.

### Public npm packages

Keep the GitHub tarballs in `target/npm/` together for offline installation. To inspect the registry packages locally, run the following against each tested build.

```sh
node scripts/stage-npm.cjs --registry
```

Registry tarballs are written to `target/npm-registry/`. To stage a Windows build on a different host, pass the path to the verified executable followed by `win32 x64 --registry`. The Windows registry package is `pinrefs-windows-x64`. The launcher uses an npm alias so Node still resolves `pinrefs-win32-x64`. The Windows executable and its OS and CPU restrictions are identical in both distributions.

Check the public version and tarball integrity for each package. A temporary `0.0.0-stage` version does not confirm availability. Test `npm install -g pinrefs` with an empty prefix and cache. For offline installs, use the launcher and matching platform tarball from the same GitHub release ZIP. Mixing registry and offline tarballs can leave the Windows alias unresolved.
