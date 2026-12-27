# A package's summary follows its own files

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What changed

A package's summary is what `corvid package publish` signs into a registry index, what `corvid package metadata` shows, what `corvid add` checks the project's package policy against and writes to `Corvid.lock`, and what `corvid package verify-registry` compares. It was made from the package's entry file alone. An import of the package's own second file left nothing to follow, so a package whose entry was harmless and whose second file wired money was summarised as harmless:

```corvid-fragment
# desk.cor, the entry file
import "./helpers" as helpers

public agent clerk(amount: Int) -> Int:
    return helpers.pay(amount)
```

where `helpers.pay` calls a tool that needs a person and costs $0.50.

| `clerk` in the package's summary | Before | Now |
| --- | --- | --- |
| needs a person | not shown | `approval_required` |
| cost | not shown | `$0.50` |
| `allow-approval-required = false` | `corvid add` took the package | refused: "package export `clerk` requires approval (it reaches effect `needs_person`, which needs a person, through the package's file `helpers.cor`), ..." |

The summary is now made from the package's own files: at publish from the entry file's folder, and at `corvid add` and `verify-registry` from where the registry serves the package, which is where a program loads it from. `corvid package publish` publishes such a package as a folder, `<scope>-<name>-<version>/`, holding the entry file and the files it imports. A package of one file is published as before.

## Which rule applies

[What may change, and how you will be told](../stability.md), "New refusals": each refusal below was a mistake all along. A package that a program could load and whose summary was whole is unaffected.

- **`corvid add` may refuse a package it took before**, when the project's package policy forbids what the package's other files do. That is the point of the fix.
- **A package with an import its summary cannot follow is refused** by publish, `corvid package metadata`, `corvid add` and `verify-registry`, with the reason:
  - an import of a file outside the entry file's folder (`import "../shared"`);
  - an import of the package's own file with no `hash:sha256:` pin, in a package served by a registry. A program loading the package from its registry already refused such an import, so the package did not load anywhere. `corvid package publish` writes these pins into the published copy (see [A package pins its own files for you](next-a-package-pins-its-own-files-for-you.md));
  - an import of another package (`corvid://...`). A program resolved it through its own `Corvid.lock`, so what it did was chosen by each project that installed the package, and the summary never said it. Packages that depend on packages are not built yet;
  - a file that does not load.
- **A package already published keeps verifying.** Its signature is checked over the summary its index carries, the one its publisher signed.

## Who is affected

- A registry holding a package whose entry imports its own files, published before this release. `verify-registry` reports its index summary as not matching what its files do. Publish it again.
- A registry holding a package that imports another package. `corvid add` now refuses it.
- A project whose package policy forbids what such a package's other files do.

## What to do

For a package of several files, keep its files in the entry file's folder and publish again; publish pins the imports between them. For a project, read the reason `corvid add` gives and decide whether to keep the package.
