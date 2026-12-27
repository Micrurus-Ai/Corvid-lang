# A package of several files builds offline

Market-readiness item 519, filed from #1365. Built on #1388 (a package pins its own files for you).

## What was weak

Since #1365 a package can have several files, published as a folder: its entry, and the files the entry imports by a relative path, each pinned by `hash:sha256:` in the published copy. The project's package cache (`target/cache/packages/<sha256>.cor`) kept only the entry. The loader chose to use the cache only for an import written `corvid://...`, so the package's second file, imported as `./helpers` from inside the package, was fetched from the registry on every build. With `CORVID_OFFLINE=1` that fetch was refused, and a project using such a package from an HTTP(S) registry could not build offline or air-gapped. (A registry on disk, `file://`, worked, because the loader reads those files directly.)

## What changed

One cache and one loader, as before; the cache now holds every file of a package.

- **Which loads use the cache.** `PackageLock::serves(url)` says whether a URL is one of a locked package's files: its entry, or a file served under the entry's folder. The loader (`dfs_collect`) keeps a pinned remote load in the cache, by its digest, when the lock serves its URL, in place of "the import was written `corvid://`". The entry is covered exactly as before (its URL is the lock entry's). The folder is worked out by `artifact_folder`, now shared with `summarize_package`, which used the same rule to decide which files belong to a package, so the two cannot drift.
- **`corvid add`** stores each of the package's other files (`PackageSummary::files`, the exact sources the summary loaded and checked against their pins) beside the entry, each by its own digest. A build online stores any that are missing, as it already did for the entry.
- **Verification.** Unchanged and now reached for every file: the loader checks the bytes it read from the cache against the pin its importer carries (the entry against the lock), before parsing. A changed cached file is refused naming the expected digest.
- **A file missing from the cache, offline.** Refused with: the file (its URL), that it is not in the project's package cache (the cache path), that `CORVID_OFFLINE=1` fetches nothing, and to build once without `CORVID_OFFLINE` or run `corvid add` for the package again. Before, the message was "artifact unavailable offline (CORVID_OFFLINE=1)".

## Alternatives considered

- **A second, per-package cache folder holding the package's files by name.** Rejected: a second cache with its own layout and its own checks, where content addressing by digest already works and every file already has a pin to check against.
- **Thread an "inside a package" flag down the loader's recursion.** Works, but adds a parameter to a recursion that already takes eleven, for something the lock already answers from the URL.
- **Cache every pinned remote import, package or not.** Wider than the item and changes what a plain `https://` import does; not taken here.

## Three tiers

Backend: an offline or air-gapped build (a CI runner with no network, a deployment image built from a committed lock and cache) now works for packages of several files. Interface and AI: nothing new; the program an assistant's actions run in is the one whose package files were checked against their pins.

## Found on the way

- **A package's file that imports another of its files could not be compiled into a program at all, online or offline.** Fixed here, in its own commit. Every imported module is checked a second time on its own (`typecheck_imported_modules`), with its imports resolved again from its path. A remote module's path is its synthetic key (`<remote:hex of its URL>`), and `root_target` treated that key as a local file, so `./util` was looked for beside a file that does not exist. With `use`, the program was refused ("the module imported as `./helpers` has no declaration named `scale`"); with an alias, `corvid check` passed and `corvid run` then failed ("bare top-level declaration reference"). The #1365 and #1388 tests load such a package with `build_module_resolution` and never compile a program that calls through it. Now `remote_import_url` (beside `remote_import_path` in `corvid-resolve`, the one encoding) gives the key's URL back, `root_target` resolves a remote module's imports against its URL, and the module's packages come from the program's `Corvid.lock` and package cache (`resolve_module_graph_in_program`), since a remote module has no folder to find a lock in. That an alias to a module that did not load let `corvid check` pass is still weak; filed for the readiness list.
- `corvid build --target web` bundles `locked_artifact_paths`, which lists only each locked package's entry in the cache, so a web bundle of a project using a package of several files does not carry the package's other files. Not fixed here: listing them needs each entry's pins read from the cached entry (or a list of files in the lock). Stated in the package reference; for the readiness list.

## Tested

See the pull request.
