# Install

The installer targets Windows, macOS and Linux. The available architectures depend on the selected release.

## Candidate runtime prerequisites

`corvid` needs no Python to start. It loads Python only when a program uses tools written in Python (`tools.py`), and then it uses whichever Python 3.8 or newer the machine has, through its shared library. On Ubuntu 24.04, that is `sudo apt install libpython3.12t64`. A program with Python tools on a machine without Python is refused at its first Python call, with that advice. Each release is checked on stock Ubuntu 22.04 and 24.04 with no Python installed, and again with Python 3.12 running Python tools.

The macOS candidate uses the Python framework at `/Library/Frameworks/Python.framework/Versions/<version>/Python`. Both `corvid` and `corvid-lsp` load it at startup. Use a framework installation of CPython 3.14 on Intel Macs or CPython 3.15 on Apple Silicon. A virtual environment alone does not supply that system path.

The Windows x64 and ARM64 candidates passed with matching-architecture CPython 3.14. The embedded Python bridge uses CPython's stable ABI. Put the Python installation directory containing `python3.dll` on `PATH` before starting Corvid. The ddaeaddc candidate also installed, served a relocated application and uninstalled on the managed Windows x64 test device. If Windows denies permission to start the staged CLI, the installer reports its SHA-256 for administrator review.

Run `corvid doctor` to check the installation and configuration. With a prebuilt CLI, missing Rust tools are informational. Source builds and native server wrappers use Cargo and rustc. Invalid configuration values cause the command to fail.

## Install scripts

The install scripts check the archive they download against the release's `SHA256SUMS.txt` before unpacking it. On a mismatch they stop and print both digests, a release whose checksums cannot be read stops the install too, and neither falls back to building from source. Only an archive you download by hand needs checking yourself: compare your archive's SHA-256 with the line for its exact filename. On Linux use `sha256sum ARCHIVE`, on macOS use `shasum -a 256 ARCHIVE`, and in PowerShell use `Get-FileHash -Algorithm SHA256 -LiteralPath ARCHIVE`. Replace `ARCHIVE` with the downloaded filename.

A candidate workflow run provides the platform archives and a separate `corvid-archive-checksums` artifact. Extract the GitHub artifact download before hashing the Corvid archive inside it. The Corvid archive contains its project license at `LICENSE`, its Rust dependency notices at `lib/corvid-rust-notices.txt`, and its standard library under `std/`.

Unix (macOS + Linux):

```sh
curl -fsSL https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.sh | sh
```

The official archive includes the matching Corvid editor extension and
language server. The installer detects VS Code, Cursor, VSCodium, and
Windsurf and installs the extension automatically, so `.cor` files are
highlighted immediately. Set `CORVID_SKIP_EDITOR_EXTENSION=1` to opt out.

Under WSL, the `code` on your path is usually the Windows editor, and a
Windows program cannot read a file in your Linux home folder. The installer
skips it and prints the extension's path; in the editor, run "Extensions:
Install from VSIX..." with that path. If WSL mounts your Windows drives
somewhere other than `/mnt`, set `CORVID_WSL_DRIVES` to that folder.

Windows (PowerShell):

```powershell
iwr -useb https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.ps1 | iex
```

The installer downloads the platform archive over HTTPS and adds the
installation's `bin` directory to `PATH`. The default root is `~/.corvid`.
If the archive is unavailable, the installer builds the CLI, language server
and native runtime from the selected release tag. It places the tools in
`bin`, the native library in `lib`, the standard library in `std` and the
Python runtime in `runtime-py`. The default `latest` selection resolves to
the latest stable release tag for source builds too.

To build for the host deliberately, set `CORVID_VERSION` to the tag you need
and run `sh install/install.sh --from-source` or
`.\install\install.ps1 -FromSource` from this checkout. This is useful on Linux
when the published binary needs a newer glibc. A source build uses the Rust
and native build tools required by that tag.
On Windows, the installer's direct Rust download selects x64 or ARM64 to
match the target selected by PowerShell.

## Upgrade or roll back

The installer lifecycle and tagged source fallback passed with fixture packages on native x64 and ARM64 runners for Linux, macOS and Windows. See the [native installer run](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/44812107983).

Set `CORVID_VERSION` to the release tag you want and rerun the same installer.
Use an earlier tag to roll back. Both the download and the source fallback
for a pinned version use the requested tag. Run `corvid --version` afterward.

From the project directory, run `corvid upgrade check .` with the newly installed CLI. It lists every line that a later release will stop compiling, by file and line, and says which ones `corvid upgrade apply` rewrites for you; a project with nothing listed is ready for the next release. Then run the application's tests. For a project that embeds Corvid libraries, the migration guide also shows how to compare the guarantees in two versions. [Upgrade and migration guide](../meta/upgrade-migrations.md)

The installer stages a candidate under `CORVID_HOME` and runs its version
command before replacing package files. A failed download and source build
leave the existing installation usable. On Linux, if moving a staged package
into place fails, the installer restores the previous files with their access
permissions and links intact. After resolving
the cause, rerun the same install command to retry. Keep your own files outside the
package directories such as `bin`, `lib`, `src` and `std`.

For an isolated installation, set `CORVID_HOME` to a dedicated directory,
`CORVID_NO_MODIFY_PROFILE=1` to skip persistent shell or Windows user
environment changes, and `CORVID_SKIP_EDITOR_EXTENSION=1` to skip editor
integration. Run the executable directly from that directory's `bin` folder.

### Rehearse an upgrade with two local archives

From the repository root, supply the two platform archives in separate directories, each with its normal release filename. Use the version printed by each CLI. Different preview builds may report the same version.

```shell
python install/test_release_archive.py previous/corvid-x86_64-pc-windows-msvc.zip 0.0.1 --upgrade-archive next/corvid-x86_64-pc-windows-msvc.zip --upgrade-version 0.0.1
```

The trial installs into a temporary home, creates an app, upgrades it and reinstalls the original archive. At each stage it serves the packaged UI, JSON route and browser assets. It also checks that rollback restores the original CLI bytes and that uninstall preserves a user-owned file. Add `--browser-matrix` to open the packaged Notes workspace in Chrome, Firefox and WebKit. This checks keyboard navigation, the Review button, the updated counter and reload at every tested install stage. It requires Python Playwright, Google Chrome and the Playwright Firefox and WebKit engines.

## From a source checkout

From the repository root, build the CLI with the workspace lockfile and
run the resulting binary through Cargo.

```sh
cargo build --locked --release -p corvid-cli
cargo run --locked --release -p corvid-cli -- --version
```

When building from a Git checkout, `corvid --version` includes the short commit ID and commit date. Moving to another commit updates the version on the next build. Cargo can reuse the CLI on an unchanged checkout, including a linked worktree.

## Verify the install

After an install or upgrade, check which CLI your shell will run. In PowerShell use `(Get-Command corvid).Source`. On macOS or Linux use `command -v corvid`. On Windows, `Get-Command corvid -All` lists every matching executable in search order. The installer puts its managed directory first on the user PATH. Open a new terminal after installation. Compare the path with the `bin` directory under your installation root and the version below with the release you selected. If an older installation comes first on `PATH`, put the intended directory first or run its executable by full path throughout the exercise.

```sh
corvid --version
corvid doctor
```

`corvid doctor` first says whether a first project can run. It can with nothing but the `corvid` binary: the starter's AI step uses recorded answers, so it needs no account or key. Doctor then lists what later features need (a C compiler for native builds, Rust for `corvid build --target server`, Rust tools and building Corvid from source, the Wasm target, a live model, Ollama, Python for `tools.py`), each marked present or not, and validates every `CORVID_*` setting that is set. It fails only on a setting that is set but invalid, or a `CORVID_MODEL` whose provider key is missing.

Inside a project, `corvid check` and `corvid run` use `src/main.cor`. For a standalone file, pass its path explicitly. If either project file is missing, the CLI identifies the missing manifest or entry file.

```sh
corvid new hello
cd hello
corvid check
corvid run
```

The run prints a greeting with the current UTC time, then a one-sentence summary of some notes from the starter's AI step, `summarize`. You need no account or API key: the project's `corvid.toml` says `answers = "recorded"`, so the model's answer comes from `answers/summarize.jsonl`, a real model's reply saved with the project. Change the notes in `src/main.cor` and the run stops and names the command that records a new answer: `corvid run --live --record`. That asks your configured model once and keeps its answer. To ask a model on every run, set `answers = "live"` and a provider's key, such as `ANTHROPIC_API_KEY`.

To confirm replay works in your installation, run `corvid trace list`, copy the JSONL path for that run, and run `corvid replay TRACE_PATH` with that path. The replay should print the original timestamp.

## Editor setup

The Corvid LSP ships in the same binary. Pick your editor:

- **VS Code**: install the `corvid-lang.corvid` extension.
- **Neovim**: `lua require'lspconfig'.corvid.setup{}` after installing
  `nvim-lspconfig`.
- **JetBrains**: install the official plugin from the marketplace.

The LSP gives you compile-time-error squiggles for every effect-row,
approval, and grounding violation as you type.

## Uninstall

Run the matching installer with its uninstall switch. From a Corvid checkout,
use one of the following commands. Set `CORVID_HOME` first if you selected
a custom installation directory.

```sh
sh install/install.sh --uninstall
```

```powershell
.\install\install.ps1 -Uninstall
```

The installer records the package directories it placed in the install root.
Uninstall removes those directories and keeps other top-level files. Keep
personal files and edits outside package directories. On Unix, uninstall
removes the shell-profile block that still matches this installation. On
Windows, it removes the user PATH entry the installer added and restores
the previous user-level `CORVID_HOME` when this installation is still selected.
Open a new terminal to pick up the changes. Editor extensions can be removed
from the editor's Extensions panel.

Older installations can lack the package receipt. The uninstaller reports
this before changing any files. For those installations, remove the known
Corvid package files from the dedicated installation directory and remove its
PATH and `CORVID_HOME` settings manually.
