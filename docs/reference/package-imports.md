# Package Imports

Corvid package imports are designed as content-addressed trust boundaries.
The source program names a semantic package URI:

```corvid-fragment
import "corvid://@anthropic/safety-baseline/v2.3" as safety
```

In a project with `corvid.toml`, a development run can resolve an exact-version import on first use. For example:

```corvid-fragment
import "corvid://@corvid/ui/v0.0.1" as ui

agent main() -> String:
    return ui.disclosure("Details", [ui.text("Hello")]).html
```

Run `corvid run src/main.cor`. Commit the resulting `corvid.toml` and `Corvid.lock` alongside the source so teammates and release builds use the same artifact. A first fetch needs access to the artifact. After a successful run, set `CORVID_OFFLINE=1` to reuse the local cache.

The compiler never resolves that URI by floating network state. It must be
locked in `Corvid.lock`:

```toml
[[package]]
uri = "corvid://@anthropic/safety-baseline/v2.3"
url = "file:///srv/corvid-registry/@anthropic/safety-baseline/v2.3/policy.cor"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
registry = "./registry/index.json"
signature = "ed25519:..."
```

The current compiler behavior is intentionally fail-closed:

- Missing `Corvid.lock` rejects every `corvid://...` package import.
- Missing lock entries reject the specific package URI.
- The loader reads the cached source or retrieves the artifact from its locked URL.
- The locked SHA-256 is verified over exact response bytes before lexing,
  parsing, resolving, typechecking, or lowering.
- Inline `hash:sha256:...` is rejected on package imports; package hashes live
  in the lockfile so source code stays semantic and the lockfile stays the
  reproducibility authority.

## Building offline

Installing a package caches its verified source in
`target/cache/packages/<sha256>.cor` inside the project. A package of several
files has each of its files cached the same way, by the file's own digest: the
entry, and every file of its own it imports by a pin. `corvid add` caches them
all, and a build online caches any that are missing. Set `CORVID_OFFLINE=1`
before running `corvid check`, `corvid build` or `corvid run` to disable
HTTP module fetches. A locked package can be rebuilt from that cache after
its registry disappears. A local registry can also supply source using a
`file://` URL or a path relative to its index. The installer records the
resolved file URL in the lockfile.

The loader checks the digest on each use: the entry against the lock, and each
other file against the pin its importer carries. If a cached file has changed,
the build is refused naming the expected digest; remove that file and restore
the original package from its locked source. An offline build with a missing
cache entry requires an accessible local source for that package; for a
package from an HTTP(S) registry it is refused naming the file, and you build
once without `CORVID_OFFLINE`, or run `corvid add` for the package again, to
cache it.

## Adding Packages

`corvid add` resolves a semantic package request through a registry index and
writes both the project manifest dependency and the concrete lock entry:

```text
corvid add package @anthropic/safety-baseline@2.3 --registry ./registry/index.json
```

A local registry can keep its index and Corvid source files together. In this
example, replace the digest with the SHA-256 of the exact bytes in `policy.cor`.

```json
{
  "packages": {
    "@anthropic/safety-baseline": {
      "versions": {
        "2.3.4": {
          "name": "@anthropic/safety-baseline",
          "version": "2.3.4",
          "url": "policy.cor",
          "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        }
      }
    }
  }
}
```

Resolution is semantic-version aware. A request for `@scope/name@2.3` selects
the highest `2.3.x` version in the index. Explicit semver requirements such as
`@scope/name@^2.3.0` are also accepted.

Before writing `Corvid.lock`, `corvid add` fetches the selected source, verifies
the registry hash, parses the module, computes its exported semantic summary,
and applies project policy from `corvid.toml`:

```toml
[package-policy]
allow-approval-required = false
allow-effect-violations = false
require-deterministic = true
require-replayable = true
require-package-signatures = true
```

Rejected packages do not write or modify the lockfile. Accepted packages store
their semantic summary in `Corvid.lock` so code review can see both the bytes
and the AI-safety contract that those bytes export.

The project manifest is updated under `[dependencies]`. When a registry is
explicitly selected, the entry is table-shaped so the source of future updates
is reproducible:

```toml
[dependencies."@anthropic/safety-baseline"]
version = "2.3"
registry = "./registry/index.json"
```

## Removing and Updating Packages

`corvid remove @scope/name` removes the dependency from `corvid.toml` and every
matching `corvid://@scope/name/...` entry from `Corvid.lock`.

`corvid update @scope/name` reads the existing `[dependencies]` version
requirement and registry, resolves the newest matching package, re-verifies the
source hash/signature/semantic policy, and rewrites the lock entry. Passing a
full spec such as `corvid update @scope/name@^2.0.0 --registry ./index.json`
also updates the manifest requirement.

## Lockfile Conflict Verification

`corvid package verify-lock` checks that the local package graph is still
coherent:

```text
corvid package verify-lock
corvid package verify-lock --json
```

The verifier checks:

- every manifest dependency has a matching locked package;
- locked versions satisfy the manifest version requirement;
- one dependency is not locked to multiple versions at once;
- duplicate package URIs and duplicate locked versions are reported;
- stale lock entries without a matching manifest dependency are reported;
- every locked package has a semantic summary;
- the locked semantic summary still satisfies the current `[package-policy]`.

That last check is important. If project policy changes from permissive to
strict, the existing lockfile is re-evaluated without reinstalling packages.
The package manager therefore treats effect profiles, approvals, replayability,
determinism, grounded outputs, and signatures as compatibility constraints, not
as comments.

## Publishing Signed Packages

`corvid package publish` creates the source artifact, computes its hash and
semantic summary, signs the package subject with Ed25519, and updates the
registry index:

Run this from a project with an Ed25519 signing seed stored outside
the repository. The file contains 64 hexadecimal digits.

```sh
corvid package publish policy.cor --name @anthropic/safety-baseline --version 2.3.4 --out ./registry --url-base file:///srv/corvid-registry/@anthropic/safety-baseline --key-file /run/secrets/signing-seed --key-id anthropic-release
```

You can also pipe the seed to `--key-file -` or use `--key-env SIGNING_SEED`
with a variable supplied by your secret manager. The old `--key` option
warns because shell history and the process list can expose its value.

The signature covers:

- package name and semantic version
- `corvid://...` package URI
- artifact URL
- SHA-256 digest
- exported semantic summary

`corvid add` verifies a version's detached Ed25519 signature against the registry's root signing key when both are present. If `require-package-signatures = true`, unsigned entries are
rejected before the lockfile changes.

### A package of several files

A package is its entry file and the files in that file's folder that it imports by a relative path. You import them as in any project:

```corvid-fragment
# pkg/desk.cor, the entry file
import "./helpers" as helpers

public agent clerk(amount: Int) -> Int:
    return helpers.pay(amount)
```

`corvid package publish pkg/desk.cor ...` publishes such a package as a folder, `<scope>-<name>-<version>/`, holding `desk.cor` and `helpers.cor`. A package of one file is still published as `<scope>-<name>-<version>.cor`.

A program loads a package's files from the registry, and Corvid fetches nothing from a registry without a `hash:sha256:` pin. So in the published copy, publish pins each import of another of the package's files to that file's digest as published, and prints each pin it wrote:

```text
pinned in the published copy: `desk.cor`: `import "./helpers"` pinned to sha256:<digest of the published helpers.cor>
```

Your source is not changed; there is nothing to recompute after an edit. The pins chain: the registry index carries the entry file's digest under the publisher's signature, the entry pins `helpers.cor`, and `helpers.cor` pins any file it imports. Changing any published file afterwards is refused by `corvid add` and by a program that loads the package, naming the import whose content-hash verification failed. A pin you write yourself is kept when it is the digest of the file it names, as you wrote it or as published; any other pin is refused.

The package's summary is made from all of its files: at publish from the folder on disk as it is published, and at `corvid add` and `corvid package verify-registry` from where the registry serves the package, which is where a program that imports it loads it from. So `clerk` is summarised as reaching what `helpers.pay` reaches, and a policy that forbids it refuses the package, naming the effect and the file:

```text
package export `clerk` requires approval (it reaches effect `needs_person`, which needs a person, through the package's file `helpers.cor`), but package-policy.allow-approval-required=false
```

Publishing, `corvid package metadata`, `corvid add` and `verify-registry` refuse a package that:

- imports a file outside its entry file's folder (`import "../shared"`); move the file into the folder;
- is served by a registry with an import of one of its own files that has no pin (one not published by `corvid package publish`); publish it again;
- pins one of its own files to a digest that is not the file's;
- imports another package (`corvid://...`). A program finds that package through its own `Corvid.lock`, so what it does would be chosen by each project that installs this one, and no summary made where the package is published could say it. Packages that depend on packages are not built yet; copy what the package needs into its own files;
- has a file that does not load.

Every file of the package is kept in the project's package cache, each by its own digest (see [Building offline](#building-offline)), so a project that uses a package of several files from an HTTP(S) registry builds with `CORVID_OFFLINE=1`.

Not built yet: `corvid build --target web` bundles only a package's entry file from the cache, so a web bundle of a project that uses a package of several files does not carry its other files.

## Registry Contract Verification

`corvid package verify-registry <index>` checks that a registry is a stateless
content-addressed source registry, not a trusted server:

```text
corvid package verify-registry ./registry/index.json
corvid package verify-registry ./registry/index.json --json
```

The verifier checks each index entry for:

- scoped package name and valid semantic version;
- canonical `corvid://@scope/name/vX.Y.Z` URI when present;
- immutable HTTP(S) `.cor` artifact URL with the concrete version in the path;
- no query strings or fragments in artifact URLs;
- 64-character SHA-256 digest;
- artifact `Cache-Control` containing `max-age=` and `immutable`;
- fetched artifact bytes matching the advertised SHA-256;
- valid UTF-8 Corvid source;
- semantic summary in the index matching the source, when present;
- Ed25519 signature validity, when present;
- no duplicate `(name, version)` entries.

A registry can therefore be hosted by static files and a CDN. The compiler and
CLI verify the bytes, signature, and semantic contract themselves.

## Package Metadata Pages

`corvid package metadata` renders a package page from the compiler's semantic
summary:

```text
corvid package metadata policy.cor \
  --name @anthropic/safety-baseline \
  --version 2.3.4 \
  --signature ed25519:anthropic-release:...
```

The Markdown output is suitable for a registry package page. The JSON output is
the same data for web frontends:

```text
corvid package metadata policy.cor --name @scope/name --version 1.0.0 --json
```

Metadata pages show:

- package identity, canonical `corvid://...` URI, and install command;
- supplied signature provenance, or `not supplied` for local source-only pages;
- public exports and their declaration kind;
- exported effect names and dangerous approval boundaries;
- grounded source/return guarantees;
- replayability and determinism declarations;
- cost notes and effect-violation counts for exported agents.

The page is intentionally generated from compiler facts rather than handwritten
README claims. If a package changes its effects, approval boundary, grounding,
or replay contract, the metadata page changes with the source.

## Finding a package

The catalog prototype at `/packages` accepts package names and task descriptions. For example, search for **expand details**, open **@corvid/ui**, and activate **Details** with the keyboard. Each entry shows the version, source, example, and import. In a project with `corvid.toml`, `corvid run` resolves missing exact-version imports using a declared dependency registry, `CORVID_PACKAGE_REGISTRY`, or the catalog index bundled with the CLI, in that order. Commit the resulting manifest and lockfile. Subsequent runs use the locked artifact and can use the verified cache offline. Set `CORVID_PACKAGE_REGISTRY` to your local catalog index during development. Build and check commands require the lock entry in advance. The editor command **Corvid: Add Package Import** reads the same catalog. [Run the catalog locally](../../web/README.md#package-discovery)

## Publishing a component with standard-library dependencies

A component can import an embedded Corvid standard module by name. For example, `import "std:ui" use View` makes the same `View` definition available in both the author's project and a project that consumes the published module. The installed compiler supplies the standard module. A relative import such as `"./std/ui"` refers to files relative to the importing module.

The [storefront picker](../../examples/storefront/src/color_picker.cor) exports `Color`, `ColorPicker`, and `color_name`. The [publisher exercise](../../scripts/verify_published_picker.py) signs that source in a local test registry, imports it into a separate theme editor, and checks type errors at the point of use. Run `python scripts/verify_published_picker.py target/debug/corvid.exe` with Playwright and Edge. Native form submission works by keyboard, and an interactive page submits a changed selection automatically.

### Inspect an installed component

Module-member completion, hover and Go to Definition use the public exports
of the exact installed package. The editor's `installed_component_source`
lookup takes the importing file and package URI, finds its project lock,
and checks the cached source against the locked SHA-256 before returning
its path and text. A missing entry or digest mismatch leaves the package
source unavailable to these editor requests.

When upgrading to a breaking version, install the new version with
`corvid add package`, update the URI in the import, and run `corvid check`.
For example, if the picker adds a required label, update the reported
call to `ColorPicker(value, "/", "Cover color")` and rerun the rendering test.
