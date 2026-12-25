# A package pins its own files for you

This page is the record the next release's notes copy under "What changed". It is not a release's notes by itself.

## What changed

A package of several files imports its own files plainly, as any project does:

```corvid-fragment
# pkg/desk.cor, the entry file
import "./helpers" as helpers
```

`corvid package publish` writes the `hash:sha256:` pin of each such import into the published copy of the package, the digest of the file as published, and prints each pin it wrote. The author's source is not changed.

| A package whose entry has `import "./helpers"` | Before | Now |
| --- | --- | --- |
| `corvid package publish` | refused, giving the line with the digest to paste | published; the published `desk.cor` has `import "./helpers" hash:sha256:<digest>` |
| after editing `helpers.cor` | recompute and paste the digest again | publish again |
| `helpers.cor` changed in the registry after publishing | refused by `corvid add` | refused by `corvid add` |

The pins chain from the entry file, whose digest the registry index carries under the publisher's signature, through every file of the package, so no published file can be swapped without being refused.

A pin the author wrote is kept when it is the digest of the file it names. When it is the digest of the file as the author wrote it, and the published copy of that file gained pins of its own, it is brought to the published digest, and publish prints that too. Any other pin is refused, as before.

## Which rule applies

[What may change, and how you will be told](../stability.md): a refusal is removed, and a program that published before publishes the same files now. A package whose own imports were all pinned by hand, correctly, is published byte for byte as before. The refusal of an unpinned import of a package's own file, added in the same release cycle, had not shipped in a release.

## What to do

Nothing. A package already pinned by hand keeps working; its pins may be removed.
