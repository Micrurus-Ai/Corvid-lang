#!/usr/bin/env sh
# Corvid installer for macOS and Linux.
#
# One-line invocation:
#   curl -fsSL https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.sh | sh
#
# Env var overrides:
#   CORVID_REPO     (default: Micrurus-Ai/Corvid-lang)
#   CORVID_VERSION  (default: latest; also accepts `nightly` for the
#                    most recent main-branch push, or any literal
#                    release tag like `v0.0.1` /
#                    `nightly-2026-06-04-d23d381`)
#   CORVID_HOME     (default: $HOME/.corvid)
#   CORVID_SKIP_EDITOR_EXTENSION=1 (opt out of automatic editor support)
#
# Canonical source: https://github.com/Micrurus-Ai/Corvid-lang/blob/main/install/install.sh
# This file is also mirrored to Micrurus-Ai/corvid-installer for the
# `iwr corvid-lang.org/install | iex` shortcut; edits MUST land here first.

set -eu

REPO="${CORVID_REPO:-Micrurus-Ai/Corvid-lang}"
VERSION="${CORVID_VERSION:-latest}"
ROOT="${CORVID_HOME:-$HOME/.corvid}"

# --- helpers --------------------------------------------------------------
step()  { printf '\033[36m==> %s\033[0m\n' "$*"; }
ok()    { printf '\033[32m    %s\033[0m\n' "$*"; }
warn()  { printf '\033[33m    %s\033[0m\n' "$*"; }
die()   { printf '\033[31merror: %s\033[0m\n' "$*" >&2; exit 1; }
have()  { command -v "$1" >/dev/null 2>&1; }

package_entries="bin lib std runtime-py extensions src LICENSE LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES.md README.md"
receipt=.corvid-package-files

# The shell startup files the installer may edit, in one list: `each_profile
# cmd` runs `cmd <file>` for each. `.bash_profile` is the one bash reads
# when macOS Terminal opens a login shell.
each_profile() {
    for rc in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.bash_profile" "$HOME/.zshrc"; do
        "$@" "$rc"
    done
}

# Remove the exact three lines added for this installation from `$1`.
remove_profile_lines() {
    rc="$1"
    [ -f "$rc" ] || return 0
    [ -f "$ROOT/.corvid-profile-${rc##*/}" ] || return 0
    CORVID_REMOVE_LINE="$(cat "$ROOT/.corvid-profile-${rc##*/}")" awk '
        { lines[NR]=$0 }
        END {
            for (i=1; i<=NR; i++) {
                if (lines[i]=="# corvid" &&
                    lines[i+1]==ENVIRON["CORVID_REMOVE_LINE"] &&
                    lines[i+2]=="export PATH=\"$CORVID_HOME/bin:$PATH\"") { i+=2; continue }
                print lines[i]
            }
        }' "$rc" > "$lock/profile"
    if ! cmp -s "$rc" "$lock/profile"; then cat "$lock/profile" > "$rc"; fi
    rm -f "$lock/profile" "$ROOT/.corvid-profile-${rc##*/}"
}

uninstall() {
    [ -d "$ROOT" ] || return 0
    ROOT="$(cd "$ROOT" && pwd -P)"
    [ -f "$ROOT/$receipt" ] || die "no installer receipt at $ROOT"
    lock="$ROOT/.corvid-installing"
    mkdir "$lock" || die "another installer is active at $ROOT"
    trap 'rm -f "$lock/profile"; rmdir "$lock"' EXIT
    trap 'exit 1' INT TERM
    # Edit only the exact three lines added for this installation.
    each_profile remove_profile_lines
    for entry in $package_entries; do
        if grep -Fxq "$entry" "$ROOT/$receipt"; then rm -rf "${ROOT:?}/$entry"; fi
    done
    rm -f "$ROOT/$receipt"
    rmdir "$lock"
    trap - EXIT INT TERM
    rmdir "$ROOT" 2>/dev/null || :
    ok "Uninstalled Corvid from $ROOT"
}

case "${1-}" in
    --uninstall) uninstall; exit 0 ;;
    --from-source) from_source=1 ;;
    '') from_source=0 ;;
    *) die "unknown installer argument: $1" ;;
esac

# The command that installs extensions into the editor whose command is
# named `$1`: the one on PATH, or on macOS the one inside the editor's app,
# which is not on PATH until the person chooses to put it there.
editor_command() {
    if have "$1"; then printf '%s\n' "$1"; return 0; fi
    [ "$os_kernel" = darwin ] || return 1
    case "$1" in
        code) app="Visual Studio Code" ;;
        cursor) app="Cursor" ;;
        codium) app="VSCodium" ;;
        windsurf) app="Windsurf" ;;
        *) return 1 ;;
    esac
    for apps in "$HOME/Applications" /Applications; do
        command="$apps/$app.app/Contents/Resources/app/bin/$1"
        if [ -x "$command" ]; then printf '%s\n' "$command"; return 0; fi
    done
    return 1
}

# Whether `$1` is on a Windows drive as WSL shows it: `/mnt/c/...`, or
# under the root WSL was told to mount drives at.
on_a_windows_drive() {
    case "$1" in
        "${CORVID_WSL_DRIVES:-/mnt}"/?/*) return 0 ;;
        *) return 1 ;;
    esac
}

# Under WSL the editor on PATH is often the Windows one. A Windows program
# is given a Linux file as a network path and refuses it
# (`ERR_UNC_HOST_NOT_ALLOWED`), so such an editor cannot be handed an
# extension that sits in the Linux home. It can when the extension is on a
# Windows drive too.
editor_cannot_read() {
    [ -n "${WSL_DISTRO_NAME:-}" ] || return 1
    where="$(command -v "$1" 2>/dev/null)" || return 1
    on_a_windows_drive "$where" && ! on_a_windows_drive "$2"
}

install_editor_support() {
    if [ "${CORVID_SKIP_EDITOR_EXTENSION:-0}" = "1" ]; then
        warn "Skipping editor support (CORVID_SKIP_EDITOR_EXTENSION=1)"
        return
    fi

    vsix="$ROOT/extensions/corvid.vsix"
    if [ ! -f "$vsix" ]; then
        warn "Bundled Corvid editor extension not found; syntax highlighting was not installed"
        return
    fi

    found=0
    for name in code cursor codium windsurf; do
        editor="$(editor_command "$name")" || continue
        found=1
        if editor_cannot_read "$editor" "$vsix"; then
            warn "Skipping syntax highlighting for $name: it is the Windows editor, which cannot read a file in this Linux folder. In it, run \"Extensions: Install from VSIX...\" with $vsix"
            continue
        fi
        step "Installing Corvid syntax highlighting with $name"
        # What the editor prints is kept off the installer's own lines and
        # shown only when it fails.
        if said="$("$editor" --install-extension "$vsix" --force 2>&1)"; then
            ok "$name will highlight .cor files automatically"
        else
            warn "$name extension installation failed; run: \"$editor\" --install-extension \"$vsix\" --force"
            [ -z "$said" ] || printf '%s\n' "$said" | sed 's/^/    /'
        fi
    done

    if [ "$found" -eq 0 ]; then
        warn "No supported editor found; to add Corvid highlighting later, open VS Code, Cursor, VSCodium or Windsurf and run \"Extensions: Install from VSIX...\" with $vsix"
    fi
}

dl() {
    if   have curl; then curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1"
    elif have wget; then wget -qO "$2" "$1"
    else die "need curl or wget on PATH"
    fi
}

# Checks the downloaded archive `$1` against the SHA-256 its release
# publishes in SHA256SUMS.txt, beside it. A release that cannot be checked,
# or a download that does not match, stops the install: nothing is
# installed, and it never falls back to building from source.
verify_archive() {
    sums_url="${url%/*}/SHA256SUMS.txt"
    dl "$sums_url" "$tmp/SHA256SUMS.txt" 2>>"$tmp/dl.log" \
        || die "could not download ${sums_url}, the release's checksums, so the download cannot be checked; nothing was installed"
    expected="$(awk -v name="$asset" '$2 == name || $2 == "*" name { print $1; exit }' "$tmp/SHA256SUMS.txt")"
    [ -n "$expected" ] || die "${sums_url} lists no checksum for ${asset}; nothing was installed"
    if   have sha256sum; then actual="$(sha256sum "$1" | awk '{ print $1 }')"
    elif have shasum;    then actual="$(shasum -a 256 "$1" | awk '{ print $1 }')"
    else die "need sha256sum or shasum on PATH to check the download"
    fi
    [ "$actual" = "$expected" ] \
        || die "the downloaded ${asset} has SHA-256 ${actual}, but its release says ${expected}; nothing was installed. Run the installer again, and report it if this repeats."
    ok "Checked against the release's SHA-256"
}

# Says what is about to be downloaded and, where it can be read, how big it
# is: the archive is a few hundred megabytes, and a silent wait reads as a
# hang on a slow link. The size is a courtesy, so nothing here can fail the
# install.
announce_download() {
    step "Downloading $2"
    megabytes=""
    if have curl; then
        megabytes="$(curl -fsSLI --proto '=https' --tlsv1.2 "$1" 2>/dev/null |
            tr -d '
' |
            awk 'tolower($1) == "content-length:" { bytes = $2 } END { if (bytes > 0) printf "%d", bytes / 1048576 }' 2>/dev/null)" || megabytes=""
    fi
    if [ -n "$megabytes" ] && [ "$megabytes" -gt 0 ] 2>/dev/null; then
        printf '    %s MB to download
' "$megabytes"
    fi
    return 0
}

# The latest stable release's tag, read from where
# `https://github.com/<repo>/releases/latest` redirects:
# `.../releases/tag/<tag>`. Prints nothing and fails when there is no
# stable release (GitHub then redirects to the release list) or the site
# cannot be reached.
latest_release_tag_from_redirect() {
    page="https://github.com/${REPO}/releases/latest"
    if have curl; then
        final="$(curl -fsSLI --proto '=https' --tlsv1.2 -o /dev/null -w '%{url_effective}' "$page" 2>/dev/null)" || return 1
    elif have wget; then
        final="$(wget -S --spider "$page" 2>&1 | sed -nE 's/^[[:space:]]*Location:[[:space:]]*([^[:space:]]+).*/\1/p' | tail -n 1)"
    else
        return 1
    fi
    final="$(printf '%s' "$final" | tr -d '\r')"
    case "$final" in
        */releases/tag/?*) printf '%s\n' "${final##*/releases/tag/}" ;;
        *) return 1 ;;
    esac
}

# --- target detection -----------------------------------------------------
os_kernel="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$os_kernel" in
    linux*)  os_id='unknown-linux-gnu' ;;
    darwin*) os_id='apple-darwin' ;;
    *)       die "unsupported OS: $os_kernel" ;;
esac

case "$(uname -m)" in
    x86_64|amd64)  arch_id='x86_64' ;;
    aarch64|arm64) arch_id='aarch64' ;;
    *)             die "unsupported architecture: $(uname -m)" ;;
esac

target="${arch_id}-${os_id}"
asset="corvid-${target}.tar.gz"

# Resolve the release URL for three CORVID_VERSION shapes:
#   - `latest`  → the most recent STABLE tag (the existing fast
#                 path). Maps to GitHub's "latest" pointer which
#                 release.yml's stable runs advance.
#   - `nightly` → the most recent nightly-channel tag (slice
#                 `35V2-P33-install-script-nightly`). Queries
#                 the GitHub API for the newest tag matching
#                 `nightly-*` and downloads from it. Nightly
#                 releases are marked as pre-releases by
#                 release.yml so they don't pollute the
#                 "latest" pointer.
#   - any other → treated as a literal release tag (e.g.
#                 `v0.0.1` for a pinned stable, or
#                 `nightly-2026-06-04-d23d381` for a pinned
#                 nightly). Maps to
#                 `releases/download/<tag>/...`.
case "$VERSION" in
    latest)
        url="https://github.com/${REPO}/releases/latest/download/${asset}"
        ;;
    nightly)
        step "Resolving most recent nightly release"
        api="https://api.github.com/repos/${REPO}/releases?per_page=30"
        # Pull the first `tag_name` whose value matches
        # `nightly-*` from the API response. `per_page=30` gives
        # us several days of headroom — even if every page-1
        # entry is somehow stable, the most recent nightly is
        # almost certainly within reach.
        # A refused request is told apart from an answer with no nightly
        # in it: GitHub answers 403 or 429 to more than 60 requests an
        # hour without a token from one address, which a shared network
        # or a CI runner reaches.
        api_failed=""
        if have curl; then
            api_body="$(curl -fsSL --proto '=https' --tlsv1.2 "$api" 2>/dev/null)" || api_failed="curl exited $?"
        elif have wget; then
            api_body="$(wget -qO- "$api" 2>/dev/null)" || api_failed="wget exited $?"
        else
            die "need curl or wget on PATH"
        fi
        if [ -n "$api_failed" ]; then
            die "GitHub's API did not answer ${api} (${api_failed}); it refuses more than 60 requests an hour without a token from one address. Use \`CORVID_VERSION=latest\` for the newest stable release, pin a nightly with e.g. \`CORVID_VERSION=nightly-2026-06-04-abc1234\`, or try again later."
        fi
        # The newest nightly by when it was published. GitHub lists
        # releases by tag name, so on a day with several nightlies the
        # first one listed is the alphabetically last commit hash, not
        # the newest. Each release's `tag_name` comes before its
        # `published_at` (assets carry no `published_at`), so pair them,
        # keep the nightlies, and take the latest time: ISO times sort
        # as text. Parsed without `jq`, which the installer does not
        # require its user to have.
        # BEGIN newest-nightly (install/test_newest_nightly.py runs this part)
        nightly_tag="$(printf '%s\n' "$api_body" \
            | grep -oE '"(tag_name|published_at)"[[:space:]]*:[[:space:]]*"[^"]*"' \
            | sed -E 's/"([a-z_]+)"[[:space:]]*:[[:space:]]*"([^"]*)"/\1 \2/' \
            | awk '$1 == "tag_name" { tag = $2 } $1 == "published_at" { if (tag ~ /^nightly-/) print $2, tag; tag = "" }' \
            | sort -r \
            | head -n 1 \
            | cut -d ' ' -f 2)"
        # END newest-nightly
        if [ -z "$nightly_tag" ]; then
            die "no nightly release is among the newest 30 at ${api}. Use \`CORVID_VERSION=latest\` for the newest stable release, or pin a nightly with e.g. \`CORVID_VERSION=nightly-2026-06-04-abc1234\`."
        fi
        ok "Resolved nightly tag: $nightly_tag"
        url="https://github.com/${REPO}/releases/download/${nightly_tag}/${asset}"
        ;;
    *)
        url="https://github.com/${REPO}/releases/download/${VERSION}/${asset}"
        ;;
esac

# Stage on the destination filesystem. Exclusive creation also serializes installers.
mkdir -p "$ROOT"
ROOT="$(cd "$ROOT" && pwd -P)"
tmp="$ROOT/.corvid-installing"
mkdir "$tmp" || die "installation already in progress or interrupted at $tmp"
stage="$tmp/new"
mkdir "$stage" "$tmp/previous" "$tmp/activated" "$tmp/archive"

cleanup() {
    result=$?
    trap - EXIT INT TERM
    if [ -f "$tmp/switching" ]; then
        for marker in "$tmp/activated"/*; do
            [ -d "$marker" ] || continue
            entry=${marker##*/}
            if [ -e "$ROOT/$entry" ]; then
                mv "$ROOT/$entry" "$stage/" || exit 1
            fi
        done
        for old in "$tmp/previous"/*; do
            [ -e "$old" ] || [ -L "$old" ] || continue
            mv "$old" "$ROOT/" || exit 1
        done
    fi
    rm -rf "$tmp"
    exit "$result"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

installed=0

# --- fast path: prebuilt archive -----------------------------------------
if [ "$from_source" -eq 1 ]; then
    step "Building from the selected source release"
elif announce_download "$url" "$asset" && dl "$url" "$tmp/$asset" 2>"$tmp/dl.log"; then
    verify_archive "$tmp/$asset"
    step "Extracting to $ROOT"
    tar -xzf "$tmp/$asset" -C "$tmp/archive"
    payload="$tmp/archive/corvid-${target}"
    [ -d "$payload" ] || payload="$tmp/archive"
    for entry in "$payload"/*; do
        [ -e "$entry" ] || continue
        mv "$entry" "$stage/"
    done
    installed=1
    ok "Staged prebuilt binary"
else
    warn "Prebuilt archive unavailable for $target"
    warn "Falling back to cargo source build (this can take 5-15 minutes)..."
fi

# --- fallback path: build from source ------------------------------------
if [ "$installed" -eq 0 ]; then
    if ! have cargo; then
        step "Installing Rust toolchain via rustup..."
        dl 'https://sh.rustup.rs' "$tmp/rustup-init.sh"
        sh "$tmp/rustup-init.sh" -y --default-toolchain stable --profile minimal
        # shellcheck disable=SC1091
        . "$HOME/.cargo/env"
    fi
    have git || die "git is required for the source build fallback. Install git and re-run."

    src="$stage/src"
    case "$VERSION" in
        latest)
            # First from where GitHub's latest-release page redirects
            # (`.../releases/tag/<tag>`). That is the website, not the API,
            # so it is not rate-limited for an unauthenticated install,
            # which a shared CI runner or office network quickly is. The
            # API is the second try.
            source_tag="$(latest_release_tag_from_redirect || true)"
            if [ -z "$source_tag" ]; then
                dl "https://api.github.com/repos/${REPO}/releases/latest" "$tmp/release.json" ||
                    die "cannot resolve the latest stable release from GitHub's website or its API (the API rate-limits unauthenticated requests); set CORVID_VERSION to a release tag"
                source_tag="$(sed -nE 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p' "$tmp/release.json" | head -n 1)"
            fi
            [ -n "$source_tag" ] || die "latest stable release is missing its tag"
            ;;
        nightly) source_tag="$nightly_tag" ;;
        *) source_tag="$VERSION" ;;
    esac
    # A version that is neither a release nor a tag is a typo or a
    # retired build: say so by name, rather than fail inside `git`.
    # `--exit-code` exits 2 only when GitHub answered and has no such tag;
    # any other failure means it could not be reached, which is not the
    # version's fault, and the clone below reports that itself.
    tag_lookup=0
    git ls-remote --exit-code --tags "https://github.com/${REPO}.git" "refs/tags/$source_tag" >/dev/null 2>&1 || tag_lookup=$?
    [ "$tag_lookup" -ne 2 ] ||
        die "${REPO} has no release or tag named \`$source_tag\`; check CORVID_VERSION, or use \`latest\` or \`nightly\`"
    step "Cloning $REPO $source_tag to $src"
    git clone --depth 1 --branch "$source_tag" "https://github.com/${REPO}.git" "$src"

    step "Building Corvid, the language server and the native runtime"
    (
        cd "$src"
        build_dir="${CARGO_TARGET_DIR:-$tmp/build}"
        artifacts="$build_dir/$target/release"
        # The runtime archive's own profile leaves out LLVM bitcode no link
        # reads (Cargo.toml says why). A tag from before it uses release.
        runtime_profile=release
        if grep -q '^\[profile\.native-runtime\]' Cargo.toml; then
            runtime_profile=native-runtime
        fi
        mkdir -p "$stage/bin" "$stage/lib"
        cargo build --locked --profile "$runtime_profile" --target "$target" --target-dir "$build_dir" -p corvid-native-runtime
        cp "$build_dir/$target/$runtime_profile/libcorvid_native_runtime.a" "$stage/lib/"
        # The plugin the runtime opens on a program's first Python call,
        # beside the runtime archive as the release archive carries it
        # (package_release.sh). A tag from before the plugin has none.
        python_plugin=""
        if [ -d crates/corvid-python ]; then
            case "$target" in
                *apple-darwin*) python_plugin=libcorvid_python.dylib ;;
                *) python_plugin=libcorvid_python.so ;;
            esac
        fi
        cargo build --locked --release --target "$target" --target-dir "$build_dir" -p corvid-cli -p corvid-lsp ${python_plugin:+-p corvid-python}
        cp "$artifacts/corvid" "$artifacts/corvid-lsp" "$stage/bin/"
        if [ -n "$python_plugin" ]; then
            cp "$artifacts/$python_plugin" "$stage/lib/"
        fi
    )
    if [ -d "$src/runtime/python" ]; then
        cp -R "$src/runtime/python" "$stage/runtime-py"
    fi
    for notice in LICENSE LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES.md; do
        if [ -f "$src/$notice" ]; then cp "$src/$notice" "$stage/"; fi
    done

    if [ -d "$src/std" ]; then
        rm -rf "$stage/std"
        cp -R "$src/std" "$stage/std"
    fi

    # Source-fallback installs do not have the release archive's bundled
    # VSIX. Package the exact checked-out extension when Node is available
    # so editor highlighting remains automatic on this path too.
    extension_src="$src/extensions/vscode-corvid"
    if [ "${CORVID_SKIP_EDITOR_EXTENSION:-0}" = 1 ]; then
        ok "Skipped packaging the editor extension"
    elif [ -d "$extension_src" ] && have npm && have npx; then
        step "Packaging Corvid editor support"
        mkdir -p "$stage/extensions"
        if npm ci --prefix "$extension_src" \
            && (cd "$extension_src" \
                && npx --yes @vscode/vsce@3.6.2 package \
                    --out "$stage/extensions/corvid.vsix"); then
            ok "Packaged Corvid editor extension"
        else
            warn "Could not package editor support from source"
        fi
    else
        warn "Node/npm not found; source fallback could not package editor support"
    fi
    ok "Built from source"
fi

# Switch only package-owned paths. Other project and user data stays in place.
if "$stage/bin/corvid" --version 2>"$tmp/version.err"; then
    cat "$tmp/version.err" >&2
else
    cat "$tmp/version.err" >&2
    if [ "$os_kernel" = linux ] && grep -Fq 'libpython3.11.so.1.0: cannot open shared object file' "$tmp/version.err"; then
        die "This Corvid release needs Python 3.11's shared library (on Debian 12: 'apt-get install libpython3.11'). Releases from v0.2.0 start without Python: install the latest instead."
    fi
    if [ "$os_kernel" = darwin ] && grep -q 'Library not loaded: .*Python.framework' "$tmp/version.err"; then
        framework=$(grep -o '/Library/Frameworks/Python.framework/Versions/[0-9.]*' "$tmp/version.err" | head -n 1)
        die "This Corvid release needs python.org's Python framework (${framework:-Python.framework}). Releases from v0.2.0 start without Python: install the latest instead."
    fi
    die "staged corvid failed its version check"
fi
if [ ! -f "$ROOT/bin/corvid" ]; then
    for entry in $package_entries; do
        if [ -e "$ROOT/$entry" ] || [ -L "$ROOT/$entry" ]; then
            die "existing files at $ROOT overlap the install. Choose a dedicated CORVID_HOME."
        fi
    done
fi
touch "$tmp/switching"
for entry in $package_entries; do
    if [ -e "$ROOT/$entry" ] || [ -L "$ROOT/$entry" ]; then
        if [ -f "$ROOT/$receipt" ] && ! grep -Fxq "$entry" "$ROOT/$receipt"; then
            [ ! -e "$stage/$entry" ] || die "package would overwrite an unmanaged path: $ROOT/$entry"
            continue
        fi
        mv "$ROOT/$entry" "$tmp/previous/"
    fi
    if [ -e "$stage/$entry" ]; then
        mkdir "$tmp/activated/$entry"
        mv "$stage/$entry" "$ROOT/"
    fi
done
for entry in $package_entries; do
    if [ -d "$tmp/activated/$entry" ]; then printf '%s\n' "$entry"; fi
done > "$tmp/receipt"
mv "$tmp/receipt" "$ROOT/$receipt"
rm "$tmp/switching"

# --- PATH wiring ----------------------------------------------------------
bin="$ROOT/bin"
quoted_root="$(printf '%s' "$ROOT" | sed "s/'/'\\\\''/g")"
home_line="export CORVID_HOME='$quoted_root'"
path_ready=0

# Add Corvid to PATH in `$1` if it exists and does not set CORVID_HOME
# itself; a file already holding this installation's lines counts.
add_profile_lines() {
    rc="$1"
    [ -f "$rc" ] || return 0
    if [ -f "$ROOT/.corvid-profile-${rc##*/}" ] &&
        grep -Fxq "$home_line" "$rc" &&
        grep -Fxq 'export PATH="$CORVID_HOME/bin:$PATH"' "$rc"; then
        path_ready=1
    elif ! grep -v '^[[:space:]]*#' "$rc" | grep -q 'CORVID_HOME'; then
        {
            if [ -s "$rc" ] && [ -n "$(tail -c 1 "$rc")" ]; then printf '\n'; fi
            printf '# corvid\n'
            printf '%s\n' "$home_line"
            printf 'export PATH="$CORVID_HOME/bin:$PATH"\n'
        } >> "$rc"
        printf '%s\n' "$home_line" > "$ROOT/.corvid-profile-${rc##*/}"
        ok "  updated $rc"
        path_ready=1
    fi
}
case "${CORVID_NO_MODIFY_PROFILE:-0}:${PATH-}:" in
    *":$bin:"*) path_ready=1; ok "$bin already on PATH" ;;
    1:*) : ;;
    *)
        step "Adding $bin to PATH in shell rc files"
        each_profile add_profile_lines
        # A new account has no startup file yet, so a new terminal would not
        # find corvid: create the one the login shell reads.
        if [ "$path_ready" -eq 0 ]; then
            # A container or a job runner may start sh with no SHELL set;
            # under `set -u` reading it bare stopped the install here.
            login_shell="${SHELL-}"
            case "${login_shell##*/}" in
                zsh) rc="$HOME/.zshrc" ;;
                bash) if [ "$os_kernel" = darwin ]; then rc="$HOME/.bash_profile"; else rc="$HOME/.bashrc"; fi ;;
                *) rc="$HOME/.profile" ;;
            esac
            if [ ! -e "$rc" ] && : > "$rc" 2>/dev/null; then
                add_profile_lines "$rc"
            fi
        fi
        [ "$path_ready" -eq 1 ] || warn "no shell startup file was changed, so a new terminal will not find corvid; add the two lines below to yours"
        ;;
esac

# GitHub Actions: each step starts a fresh non-interactive shell that
# does not source ~/.profile / ~/.bashrc / ~/.zshrc, so writing to
# those files (above) does not propagate PATH to the next step.
# Appending to $GITHUB_PATH / $GITHUB_ENV is how a step makes PATH
# and env vars visible to the rest of the job.
if [ -n "${GITHUB_PATH-}" ] && [ -w "${GITHUB_PATH}" ]; then
    printf '%s\n' "$bin" >> "$GITHUB_PATH"
    ok "Appended $bin to \$GITHUB_PATH for subsequent steps"
fi
if [ -n "${GITHUB_ENV-}" ] && [ -w "${GITHUB_ENV}" ]; then
    printf 'CORVID_HOME=%s\n' "$ROOT" >> "$GITHUB_ENV"
fi

export CORVID_HOME="$ROOT"
export PATH="$bin:$PATH"

# --- editor support -------------------------------------------------------
# Official release archives carry a version-matched VSIX. Installing it
# here makes opening any `.cor` file colorful immediately; no separate
# Marketplace search or manual extension step is required.
install_editor_support

# --- verify ---------------------------------------------------------------
if [ -x "$bin/corvid" ]; then
    step "corvid doctor"
    "$bin/corvid" doctor || warn "doctor reported issues; see output above"
else
    warn "corvid not found at $bin/corvid -- install may be incomplete"
fi

printf '\n\033[32mCorvid installed at %s\033[0m\n' "$ROOT"
if [ "$path_ready" -eq 1 ]; then
    printf 'Open a shell with the updated PATH, then try:\n'
else
    printf 'To use Corvid in your current shell, run:\n'
    printf '  %s\n' "$home_line" 'export PATH="$CORVID_HOME/bin:$PATH"'
    printf 'Then try:\n'
fi
printf '  corvid new hello\n'
printf '  cd hello\n'
printf '  corvid check\n'
printf '  corvid run\n'
