# Contributing to Pinrefs

Start with the closest example in the [command reference](docs/cli.md). For a bug report, include your operating system, installation method, `pinrefs --version`, the command with any private information removed, the exit code, and the output you observed. For a security issue, follow the [private reporting instructions](SECURITY.md).

## Run the checks

Use stable Rust, Node.js 20 or later, and npm. Fetch Rust dependencies once, then run the checks below. The default Rust tests use local fixtures.

```sh
cargo fetch --locked
cargo fmt --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
cargo test --locked --offline --release
node scripts/notices.cjs --check
npm test
```

On macOS or Linux, also run `node scripts/check-registry.cjs`, `./scripts/check-install.sh`, and `./scripts/package.sh`. The registry check serves tarballs on localhost, and the installer check uses a temporary directory.

For changes to Pinterest retrieval, run `cargo test --locked --release --test live -- --ignored` separately. It makes real guest requests and exercises keyword search, boards, single Pins, downloading, and repair. Stop if the service refuses or limits requests.

## Make a change

- Add a focused regression test with synthetic input for any bug you fix. Keep browser cookies, real search exports, and third-party images out of the repository.
- Keep source parsing in `source`, guest HTTP requests in `network`, and input validation in `model`. `library` manages the directory and manifest, `media` verifies files, and `gallery` renders the static HTML. `main` owns the CLI and exit codes.
- Check both human-readable and JSON output when changing a command. Update the [command reference](docs/cli.md) and [release guide](docs/releasing.md) when their instructions change.
- Include `Cargo.lock` when changing dependencies and rerun `node scripts/notices.cjs` to refresh the third-party notices.
