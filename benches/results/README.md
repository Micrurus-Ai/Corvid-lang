# Published benchmark results

The files here are the measurements behind numbers Corvid publishes. They are kept in the repository on purpose: a published number links to the run it came from, and `corvid bench compare` reads its session from here.

`benches/.gitignore` ignores this folder, so a local run is never committed by accident. A result is published by adding it deliberately (`git add -f`) in the same change as the document that cites it.

- A dated folder (`2026-04-17-marketable-session/`) is one benchmark session: its raw output and a README saying how it was run.
- A `.json` file is one measured run that a guide cites, named for what it measured (`reading-concurrent-saves.json`).

Before removing a file, search the repository for its path. Almost every file is cited by [the performance guide](../../docs/guides/performance.md), by a benchmark's own README, or by the CLI.
