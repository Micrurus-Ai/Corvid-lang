# A package pins its own files for you

Market-readiness item 517, filed from #1365.

## What was weak

Since #1365, a package of several files had to import its own files with a `hash:sha256:` pin written by hand (`import "./helpers" hash:sha256:...`), and `corvid package publish` refused an unpinned one with the line to paste. Every edit to a helper file meant recomputing the digest, and an edit to a file two imports deep meant recomputing every digest above it.

## The options

- **(a) A command writes the pins into the author's source** (`corvid package pin`, or publish rewriting the file). Visible, but the author's source gains digests that go stale on the next edit, so the papercut moves rather than goes: the source is wrong between an edit and the next pin run, and a second command exists only to tend generated text.
- **(b) Publish pins own-file imports in the published copy only.** The author writes `import "./helpers"`; the published files carry the pins; the loader, the lock and the index are unchanged.
- **(c) Own files need no pin; the index and the lock carry each file's hash.** Also lets the author write plain imports, but needs a new index field under the signature, a new lock field, and a loader that, when it meets an unpinned relative import inside a remote module, finds which locked package that module belongs to and takes the pin from there. That is a second integrity mechanism beside the import pin every remote load already checks.

## The choice: (b)

It is the option where the author writes plain `import "./helpers"` and nothing can be tampered with, with one integrity mechanism. The registry index carries the published entry's digest under the publisher's signature (`package_signature_subject` covers `sha256`); the published entry pins each package file it imports by the digest of that file as published, pins included; and so on down. A changed file breaks the pin of the file that imports it, or the index's digest for the entry, and the loader that every program and `corvid add` use refuses it, as it refuses any pinned remote import that does not match. Nothing in the loader, the lock or the index format changed.

Nothing is hidden: publish prints each pin it wrote (`pinned in the published copy: ...`), and the published files are in the registry for anyone to read. The published copy differs from the author's file only by those pins.

(c) stays a possible later form, if packages come to depend on packages and the index grows a dependency list anyway; it would not make anything more secure than (b).

## What changed

- **`modules/package_pins.rs`: `pin_package_files(entry, folder)`.** Walks the package's own files from the entry, after the files each one imports, and returns each file's published source: a pin inserted after the path of each unpinned import of a package file, the digest of that file as published. A pin the author wrote is kept when it equals that digest; when it is the digest of the file as written (whose published copy gained pins of its own), it is brought to the published digest, and that is printed too; any other pin is kept, and the loader refuses the mismatch. Imports it cannot pin (outside the folder, unreadable, in a cycle) are left for the summary to refuse with its reason. Paths are found with `resolve_child_target`, the loader's own resolution.
- **`summarize_package(PackageFiles::Folder)`** summarises the package as published: the pinned entry source, and the other files through the loader's `open_source` hook (`summarize_root` now takes it). So what publish signs is made from exactly the bytes it writes, and `corvid add` and `verify-registry`, which summarise from the served files, read the same bytes. `PackageSummary` gains `entry_source` and `pins_written`. The refusal of an unpinned own-file import now applies only to a package served by a registry (one not published by this command), and says to publish it again.
- **`publish_package`** writes the pinned entry and files, computes the index digest over the pinned entry, and returns `pinned` in `PublishPackageOutcome`; the CLI prints each line.
- `corvid package metadata` uses the same `summarize_package`, so it takes plain imports too.

## Stability

The refusal removed here was added by #1365, which has not shipped in a release. A package already pinned correctly by hand publishes byte for byte as before. Release note `docs/releases/next-a-package-pins-its-own-files-for-you.md`; #1365's release note and learnings entry updated to match.

## Three tiers

The backend gains nothing new; the guarantee that an assistant or a program gets exactly the package whose summary was signed now costs the author nothing. Nothing for the interface.

## Tested

See the pull request.
