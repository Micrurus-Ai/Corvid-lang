# A package's summary follows its own files

Market-readiness item 479, filed and done here. Found while building #1362 (item 469).

## What was wrong

`summarize_package_source` (corvid-driver/src/modules.rs) made a package's summary from its entry source with no file. A relative import (`import "./helpers"`) or a `corvid://` import inside the package could not be loaded from no file, and the summary dropped any import that did not load. So a package whose entry was harmless and whose second file called a tool that needs a person was summarised, published, signed and locked as harmless, and passed `allow-approval-required = false`.

The registry also could not carry a second file: `corvid package publish` wrote only the entry. A program that imported the package loaded it from its URL and resolved `./helpers` beside that URL, requiring a pin, so the package only worked if someone placed `helpers.cor` beside the artifact by hand, and then its summary still said nothing about it.

## What changed

- **One loader, with an admission hook.** `resolve_module_graph` is now a thin wrapper over `load_module_graph(root_file, root_target, package_lock, admit, open_source)`. `admit` is asked about each import before the loader follows it. Normal compilation passes none, so nothing changes there.
- **`summarize_root`** replaces `summarize_module_source`. It loads the graph first and resolves the root's `use` variants from the loaded modules (it used to read them separately with `resolve_at_path`), then checks and summarises as before, and also returns the load errors. `summarize_module_file` (`corvid audit`) calls it with the file's own folder and lock, ignoring load errors as before.
- **`modules/package_files.rs`: `summarize_package(source, PackageFiles)`.**
  - `PackageFiles::Folder(entry)` (publish, metadata) loads from the entry's folder on disk; `PackageFiles::Artifact(url)` (add, verify-registry) loads from where the registry serves the entry. Both are the loader every program uses.
  - The admission hook keeps the walk inside the package: a relative import is followed only to a file inside the entry's folder (or under the artifact URL's folder); one that leaves it is refused. A relative import of a package file without a `hash:sha256:` pin is refused, with the line to write (the digest is computed from the file on disk at publish). A `corvid://` import inside a package is refused. A pinned `https://` import is followed, as before.
  - Any import that does not load refuses the summary, never leaves it smaller.
  - It returns the package's other files with their exact sources, and for each export that needs approval, an effect that makes it need one and the package file whose tool uses that effect.
- **Publish** writes a package with other files as a folder, `<scope>-<name>-<version>/<entry file name>` plus those files at their paths from it; the index URL points at the entry inside the folder. A one-file package keeps the old `<stem>.cor` layout.
- **`corvid add`** summarises from the artifact URL; a summary that cannot be made is now a refusal (`Rejected`), not an error. The policy refusal for an export that needs approval names the effect and the file: `package_policy_violation` takes a `reached_through` callback; `verify-lock` passes none.
- **The loader reads a `file://` remote module** (a file a package in a local registry imports from beside itself). Before, only the package's own entry could be read from `file://`; anything else went to the HTTP client and failed. It is still pinned like every remote module.

## Decisions

- **What `corvid://` inside a package resolves to: nothing; it is refused.** A program resolves `corvid://` through the `Corvid.lock` of the project being compiled (`resolve_child_target`, `ImportSource::PackageCorvid`, with the root's lock for the whole graph). So a package's `corvid://` import means whatever version each consumer locked, or fails in a consumer that locked none. No summary made where the package is published could say what it reaches, and resolving it from the consumer's lock at `corvid add` would make the summary depend on the consumer, which the publisher's signature cannot cover. The index has no dependency list to pin it with. Refusing is the narrowing that keeps the summary true; packages depending on packages (declared, pinned in the index and covered by the signature) is the widening, filed below.
- **Pins on a package's own files.** The loader fetches nothing remote without a pin, and a program loads a package's files from the registry, so an unpinned `./helpers` never loaded for a consumer. Requiring the pin at publish makes publish refuse what consumers already could not load, with the exact line to paste. A pin per file is a papercut; the stronger form (the index and lock carry the package's file hashes, so source needs no pins) is filed.
- **Same summary at publish and at add.** Publish summarises from the folder, add and verify-registry from the served files; both go through the same loader and checker, and the summary carries no paths, so they agree. The signature is still checked over the index summary (#1362), so packages already published keep verifying.
- **No new error codes.** Refusals from the admission hook are messages of the package commands, never diagnostics of a compiled program, so they did not need entries in the error reference. Load errors are rendered by the pipeline's own `module_load_error_diagnostics`, with package file names put in place of the loader's keys.
- **Release note** `docs/releases/next-a-package-summary-follows-its-own-files.md`, under [stability](../docs/stability.md) "New refusals".
- **Three-tier questions.** Backend: the package's summary is the checker's analysis over all of the package's files. Interface: nothing yet. AI: the summary is what a person or an assistant reads before trusting a package, and the refusal now says which effect and which file.

## Found

- (Filed in the PR body, unnumbered.) Packages cannot depend on packages. Stronger: an index entry declares its `corvid://` dependencies with pinned versions and hashes, covered by the signature, and the summary follows them.
- (Filed in the PR body, unnumbered.) A package's own files must be pinned by hand in its source. Stronger: the index and lock carry the hash of each package file, so `import "./helpers"` needs no pin.
- (Filed in the PR body, unnumbered.) The project's package cache keeps only a package's entry, so a package of several files served over HTTP(S) cannot be built with `CORVID_OFFLINE=1`. Stronger: cache every pinned module of a locked package.

## Tested

In WSL, sharing a cargo target directory with other sessions.

- `cargo test -p corvid-driver --test package_summary_follows_its_own_files`: 6 passed. All 6 failed with the source changes reversed (`git apply -R`): the published and added summaries did not say `clerk` needs a person or costs $0.50, the policy did not refuse, and the escaping, unpinned and `corvid://` imports were not refused.
  One of them also loads the installed package from a program in the project through its lock: the entry and its second file both load.
- `cargo test -p corvid-driver --test module_summary_follows_calls`: 5 passed.
- `cargo test -p corvid-driver --lib -- package modules summary`: 50 passed.
- `cargo check --workspace --tests`: no errors or warnings.
- Not run locally: the full test suite; CI runs it (`full-ci`).

## Not tested

- `corvid package verify-registry` over a package of several files: it needs an HTTP(S) server with immutable cache headers; it uses the same `summarize_package` as `corvid add`.
- A program importing a package of several files from an HTTP(S) registry end to end; the loader path (pinned relative import beside a remote module) is the one that already existed.
- Windows paths for the folder boundary; the tests ran on Linux.
