# A package of several files builds offline

This page is the record the next release's notes copy under "What changed". It is not a release's notes by itself.

## What changed

The project's package cache keeps every file of a package, each by its own digest, not only the entry. `corvid add` caches them all, and a build online caches any that are missing.

| A project using a package of several files from an HTTP(S) registry | Before | Now |
| --- | --- | --- |
| build with `CORVID_OFFLINE=1` | refused: the package's second file is fetched again | builds from the cache |
| a cached file changed | refused by its pin | refused by its pin |
| a file missing from the cache, offline | "artifact unavailable offline" | refused naming the file, saying to build once online or run `corvid add` again |

## Which rule applies

[What may change, and how you will be told](../stability.md): a refusal is removed and a message is reworded. A program that built before builds the same way; nothing written by an earlier release is read differently.

## What to do

Nothing. Run `corvid add` again, or build once online, to fill the cache of a project that already uses such a package.
