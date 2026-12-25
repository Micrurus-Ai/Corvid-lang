# A package pins its own files for you

The files of a package import each other plainly, as in any project:

```corvid-fragment
# pkg/desk.cor, the entry file
import "./helpers" as helpers

public agent clerk(amount: Int) -> Int:
    return helpers.pay(amount)
```

`corvid package publish pkg/desk.cor ...` writes the `hash:sha256:` pin of each such import into the published copy of the package, and prints each one:

```text
pinned in the published copy: `desk.cor`: `import "./helpers"` pinned to sha256:<digest>
```

Your source is not changed, so there is nothing to recompute after editing `helpers.cor`: publish again.

Why the pins are there: a program loads a package's files from the registry, and Corvid fetches nothing from a registry without a pin. The pins chain from the entry file, whose digest the registry index carries under the publisher's signature, through every file of the package (`helpers.cor` pins what it imports, and so on). A file changed in the registry after publishing is refused by `corvid add`, naming the import whose content-hash verification failed.

A pin you wrote yourself is kept when it is the digest of the file it names, as you wrote it or as published. Any other pin is refused.

Not covered yet: the same as for [a package of several files](2026-12-25-a-package-summary-follows-its-own-files.md): a package cannot depend on another package, and only the entry file is kept in the project's package cache.
