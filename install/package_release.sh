#!/bin/bash
# Package the built release for TARGET as dist/corvid-TARGET.FORMAT, where
# FORMAT is tar.gz or zip. Run after the release binaries are built under
# target/TARGET/release and their notices are in target/corvid-rust-notices.txt.
#
# The release workflow and the pull-request release archive check both call
# this script, so the archive a pull request checks is laid out exactly as
# the one a release publishes.
set -euo pipefail
target="$1"
format="$2"
name="corvid-$target"
stage="dist/$name"
release="target/$target/release"
# The runtime archive is built with the native-runtime profile (Cargo.toml).
runtime="target/$target/native-runtime"

# Bundle the editor grammar with the compiler release rather than requiring
# a separately published Marketplace version. The installer feeds this VSIX
# to every supported editor CLI it finds, so highlighting is automatic and
# version-matched with Corvid.
mkdir -p dist
# The extension is "version-matched with Corvid": its version is the
# workspace's, or packaging stops (first-hour audit, macOS run 9: it said
# 0.0.1 in a 0.2.0 release).
workspace_version="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
extension_version="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' extensions/vscode-corvid/package.json)"
# A test release (0.2.6-beta.1) carries the extension of the release it
# tests (0.2.6): an extension's version cannot hold a prerelease part.
release_version="${workspace_version%%-*}"
if [ "$extension_version" != "$release_version" ]; then
  echo "the editor extension is $extension_version but Corvid is $workspace_version; set \"version\" in extensions/vscode-corvid/package.json to $release_version" >&2
  exit 1
fi
# Node on Windows needs the Windows form of the path, which Git Bash's
# `pwd -W` gives; elsewhere `pwd -W` fails and the plain path is right.
root="$(pwd -W 2>/dev/null || pwd)"
npm ci --prefix extensions/vscode-corvid
(
  cd extensions/vscode-corvid
  npx --yes @vscode/vsce@3.6.2 package --out "$root/dist/corvid.vsix"
)

rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/lib" "$stage/extensions"
case "$target" in
  *windows*) exe=.exe ;;
  *)         exe= ;;
esac
cp "$release/corvid$exe" "$release/corvid-lsp$exe" "$stage/bin/"
cp target/corvid-rust-notices.txt "$stage/lib/"
cp LICENSE "$stage/"
cp dist/corvid.vsix "$stage/extensions/"
# The runtime staticlib sits under `lib/` beside `bin/`, where
# `staticlib_discovery::SiblingLibDir` finds it after install
# (`$CORVID_HOME/lib/<name>`) with no environment setup.
case "$target" in
  *windows-msvc*) cp "$runtime/corvid_native_runtime.lib" "$stage/lib/" ;;
  *)              cp "$runtime/libcorvid_native_runtime.a" "$stage/lib/" ;;
esac
# The linker consumes the object code, not Rust's embedded bitcode. The
# native-runtime profile leaves bitcode out of every object Corvid builds;
# the Rust standard library ships compiled with it, about 9 MB, which these
# strip. Windows keeps that share for now (its archive check allows it by
# name). Keep the archive's link symbols and the original build outputs.
case "$target" in
  *-linux-gnu)
    objcopy --strip-debug --remove-section=.llvmbc --remove-section=.llvmcmd \
      "$stage/lib/libcorvid_native_runtime.a"
    strip "$stage/bin/corvid" "$stage/bin/corvid-lsp"
    ;;
  *-apple-darwin)
    # GNU objcopy does not read Mach-O; the LLVM one from the Rust
    # toolchain's llvm-tools component does (release.yml installs it).
    host="$(rustc -vV | sed -n 's/^host: //p')"
    llvm_objcopy="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-objcopy"
    "$llvm_objcopy" --strip-debug --remove-section=__LLVM,__bitcode --remove-section=__LLVM,__cmdline \
      "$stage/lib/libcorvid_native_runtime.a"
    # strip keeps the ad-hoc signature valid, so the binaries still start.
    strip "$stage/bin/corvid" "$stage/bin/corvid-lsp"
    ;;
esac
# Python on demand: the plugin the runtime opens on the first Python call.
case "$target" in
  *windows-msvc*) cp "$release/corvid_python.dll" "$stage/lib/" ;;
  *apple-darwin*) cp "$release/libcorvid_python.dylib" "$stage/lib/" ;;
  *)              cp "$release/libcorvid_python.so" "$stage/lib/" ;;
esac
cp -R std "$stage/std"
# The `corvid_runtime` Python package ships beside the binary, so the
# `corvid serve` tools.py autoloader finds it at `$CORVID_HOME/runtime-py/`
# with no PYTHONPATH or `pip install` (the package is not on PyPI).
cp -R runtime/python "$stage/runtime-py"
for file in LICENSE-MIT LICENSE-APACHE README.md; do
  if [ -f "$file" ]; then cp "$file" "$stage/$file"; fi
done

case "$format" in
  tar.gz) (cd dist && tar -czf "$name.tar.gz" "$name") ;;
  zip)    pwsh -NoProfile -Command "Compress-Archive -Path 'dist/$name' -DestinationPath 'dist/$name.zip' -Force" ;;
  *)      echo "Unknown archive format $format; expected tar.gz or zip" >&2; exit 1 ;;
esac
