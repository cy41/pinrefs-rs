# Pinrefs command reference

[Home](../README.md) · [简体中文](cli.zh-CN.md) · [Building and distributing](releasing.md)

```text
pinrefs [--json] <command> [options]
pinrefs --version
pinrefs <command> --help
```

| Command | Use it to | Network access |
| --- | --- | --- |
| [`search`](#search) | Preview Pinterest results or save them to a gallery | Yes |
| [`save`](#save) | Download a selection from a saved preview | As needed |
| [`list`](#list) | Read a gallery's manifest | No |
| [`verify`](#verify) | Check the image files in a gallery | No |
| [`skill`](#skill) | List client paths and install the included skill | No |
| [`resume`](#resume) | Fill gaps, repair files, and rebuild the HTML | As needed |

## `search`

```text
pinrefs search <QUERY_OR_URL> [-n <COUNT>] [--download [-o <DIRECTORY>]] [--json]
```

Use keywords, a Pinterest search URL, a public board URL, or a single Pin URL. Use full Pinterest HTTPS links. Keywords can be up to 300 characters. `-n` or `--limit` accepts 1–50 and defaults to 12. Search and board queries read the first batch of results. The count can be lower after filtering ads and entries without a usable original image. A single Pin URL returns the matching Pin.

Search previews print a list without creating a gallery. Add `--download` to save the results and generate `index.html`. `-o` or `--output` requires `--download`.

```sh
pinrefs search 'editorial design' -n 8 --json > hits.json
pinrefs search 'https://www.pinterest.com/search/pins/?q=editorial%20design' -n 8
pinrefs search 'https://www.pinterest.com/panora_watch/uiux/' -n 4 --download -o ./board
pinrefs search 'https://www.pinterest.com/pin/177962622755068364/' --download -o ./pin
```

For an unsupported URL, open the Pinterest page and copy its full address. For a guest Pin ID that cannot be opened by itself, use the original preview JSON with `save`. Short links, private content, and video streams are outside the supported inputs. Video entries can produce a still cover image.

## `save`

```text
pinrefs save <INPUT> [--pick <NUMBERS>] [--title <TITLE>] [-o <DIRECTORY>] [--json]
```

Pass a preview JSON file or `-` to read standard input. Pinrefs accepts its own preview format and a `pinterest-dl` JSON export for a single source. The input must contain 1–100 items and fit within 4 MiB. Pinrefs reads the original image URLs and validates the downloads independently of any local paths or hashes supplied in the input.

Use `--pick` to choose unique item numbers, starting at 1, in the order you want them displayed. With no `--pick`, Pinrefs saves every item. Use `--title` to name the gallery and `-o` or `--output` to choose its directory. You can add a `caption` to an item in the preview JSON. Keep the original image URL and Pin ID intact, including any `e1_` prefix.

```sh
pinrefs search 'packaging design' -n 12 --json > hits.json
pinrefs save hits.json --pick 2,6,1 --title 'Packaging' -o ./packaging --json
pinrefs search 'studio portraits' -n 4 --json | pinrefs save - --pick 1,3 -o ./portraits
```

Use an empty directory or one containing the same selection. Choose a new directory if you change the items, order, or title. When you leave out `--output`, Pinrefs generates a directory name from the title and a fingerprint of the selection under `PINREFS_HOME` or `~/.local/share/pinrefs`. For automated workflows, set an explicit directory or read `path` from the JSON result.

## `list`

```text
pinrefs list <DIRECTORY> [--json]
```

Reads `manifest.json` without opening any image files. Use it to inspect a selection and see which items the manifest records as pending. Run `verify` to check the files on disk.

```sh
pinrefs list ./packaging
pinrefs list ./packaging --json
```

## `verify`

```text
pinrefs verify <DIRECTORY> [--json]
```

Checks that each recorded image exists and matches its byte size, file format, dimensions, and SHA-256 hash. Verification leaves the manifest and images untouched. GIF and animated WebP checks decode the first frame. Supported images are JPEG, PNG, GIF, and WebP, up to 32 MiB and 60 million pixels per image.

```sh
pinrefs verify ./packaging --json
```

## `resume`

```text
pinrefs resume <DIRECTORY> [--json]
```

Reads an existing `pinrefs/1` manifest, reuses images that pass verification, and downloads missing or damaged images. It also rebuilds `index.html`, even when all images are available locally. If a run stopped before the initial manifest was saved, repeat the original `save` or `search --download` command.

```sh
pinrefs resume ./packaging --json
pinrefs verify ./packaging
```

Pinrefs locks the directory while writing and saves progress after each successful item. If Pinterest returns an image at the expected dimensions with different bytes, Pinrefs saves it under its new hash and reports the change in `changed`. If the original bytes are still available, they remain at their existing path. Back up a gallery before repairing it when you need to preserve the exact snapshot.

Pinrefs stops further downloads after an HTTP 401, 403, or 429 response. If access is refused or rate limited, stop and try again only after access is available.

## Output and exit codes

`--json` works with every subcommand. Completed and partial results are written to stdout. Command and input errors are written to stderr as a JSON object with an `error` field. `--help` and `--version` print plain text.

| Exit code | Meaning | What to check |
| --- | --- | --- |
| `0` | Command completed successfully | Read the result on stdout. |
| `2` | Invalid arguments, unsupported input, or unusable data | Check the command's help, the source URL, or the input JSON. A missing gallery directory or an incompatible selection also uses this code. |
| `4` | The operation could not complete because of a network or file I/O error | Read stderr, then check access to Pinterest, permissions, or available storage. |
| `5` | Gallery is incomplete and has a status result | Read `invalid`, `pending`, and, for download operations, `failed` from stdout when using `--json`. |

Individual image download failures are reported in `failed` in the gallery result. This allows `save` and `resume` to return the images that succeeded alongside the items still needing attention.

- `planned` is the number of items in the selection. `count` counts the usable records, and `unique_count` counts distinct image hashes. In `list`, this is based on manifest records. Use `verify` for an on-disk count.
- `invalid` and `pending` contain one-based item numbers. `failed` includes the item number and error for each failed attempt. `changed` reports previous and new hashes for items restored with different bytes.
- `downloaded` counts images downloaded in this run. `cached` counts entries fulfilled from verified local files or reused downloads in the same run.
- `path`, `gallery` when present, and `manifest` are absolute paths. Each item’s `file` is relative to the gallery directory. Keep `index.html`, `manifest.json`, and `images/` together when moving or sharing a gallery.
- `pin_url` links to the Pin, `link` is an optional external source link, and `pinner` identifies a Pinterest account. Check the actual source for attribution.

## Switch from the Python installation

On macOS or Linux, the repository’s `./install.sh` installs the CLI at `~/.local/bin/pinrefs` and the skill at `~/.agents/skills/pinterest-research`. This is the same user directory that `pinrefs skill install codex --global` uses. See the [skill guide](skills.md#native-installer-on-macos-and-linux) for upgrades and older native archives.

```sh
./install.sh              # Install or upgrade the Rust version
./install.sh --switch     # Switch from the Python installation in ~/pinrefs
./install.sh --rollback   # Restore the original CLI and skill if still present
```

Run `command -v pinrefs` to see which executable your shell uses. For release downloads and npm tarball installation, see the [homepage](../README.md).

## `skill`

```sh
pinrefs skill list --json
pinrefs skill install codex claude-code --dry-run
pinrefs skill install claude-code --global
pinrefs skill install --dir ./custom/skills
```

Defaults to the current project and `codex`. Use client IDs from `list`. A custom directory is the parent of `pinterest-research` and cannot be combined with a target or `--global`. [Client guide](skills.md)
