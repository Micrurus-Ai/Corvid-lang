# A source install carries the Python plugin

Found by pc while building `import python`, and filed as readiness item 509 with #1284.

## What was wrong

A release archive carries the plugin the runtime opens on a program's first Python call, `lib/libcorvid_python.{so,dylib}` or `lib/corvid_python.dll` (`install/package_release.sh`). When the installer falls back to building from source, `install.sh` and `install.ps1` built `corvid-cli`, `corvid-lsp` and the native runtime but not `corvid-python`, and copied no plugin. On such an install, a program with `import python` had no plugin to open.

## What changed

Both installers build `corvid-python` with the tools and copy the plugin into `lib/`, under the file name the release archive uses, when the checked-out tag has `crates/corvid-python`. A tag from before the plugin builds as it did.

## Tested

- `install/test_source_install.py` builds a fixture repository's tag through `install.sh`. Its first run's tag has a `corvid-python` crate, and the plugin must be installed in `lib/`. Its second run's tag has none, and no plugin may be installed. With the old `install.sh`, the first run failed: no plugin in `lib/`.
- `sh -n install/install.sh` passes.

## Not tested

- `install.ps1` on Windows. No Windows machine was at hand. The installer workflow's Windows job runs the same fixture test.
- `import python` on a real source install. The fixture's plugin is an empty library; the path the runtime opens is the release archive's, unchanged here.
