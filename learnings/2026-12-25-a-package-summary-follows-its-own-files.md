# A package's summary follows its own files

A package can be more than one file: its entry file and the files in that file's folder that it imports by a relative path. The package's description (what `corvid package publish` signs into the index, what `corvid add` checks the project's package policy against and writes to `Corvid.lock`) now follows the entry's calls into those files.

```corvid-fragment
# pkg/desk.cor
import "./helpers" hash:sha256:<digest of helpers.cor> as helpers

public agent clerk(amount: Int) -> Int:
    return helpers.pay(amount)
```

When `helpers.pay` calls a tool that needs a person and costs $0.50, `clerk` is published as `approval_required` with a cost of $0.50, and `corvid add` in a project with `allow-approval-required = false` refuses it:

```text
package export `clerk` requires approval (it reaches effect `needs_person`, which needs a person, through the package's file `helpers.cor`), but package-policy.allow-approval-required=false
```

Before, the description came from `desk.cor` alone, and `clerk` was described as doing nothing.

How a package of several files works:

- `corvid package publish pkg/desk.cor ...` publishes it as a folder, `<scope>-<name>-<version>/`, holding `desk.cor` and `helpers.cor`. A one-file package is published as `<scope>-<name>-<version>.cor`, as before.
- The description is made from the folder at publish, and from where the registry serves the package at `corvid add` and `corvid package verify-registry`, by the loader that compiles every program.
- Each import of the package's own file needs its `hash:sha256:` pin, because a program loads the package's files from the registry and Corvid fetches nothing from there unpinned. Publishing without one is refused, with the line to write.
- An import that leaves the entry file's folder (`import "../shared"`) is refused.
- An import of another package (`corvid://...`) inside a package is refused. A program would find it through its own `Corvid.lock`, so each project that installed the package would choose what it does.

Not covered yet:

- A package cannot depend on another package.
- Only a package's entry file is kept in the project's package cache; with a registry served over HTTP(S), a build with `CORVID_OFFLINE=1` cannot load the files beside it.
- An import of a package's own file needs a pin written by hand, which changes whenever the file does.
