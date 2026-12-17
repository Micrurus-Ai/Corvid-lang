### The starters are formatted

**Why.** A tester ran `corvid fmt` on the board they had just been given by `corvid new board`, and it rewrote the file: the board's own source was not written the way the formatter writes (readiness item 190). Nothing in the help said that `corvid fmt` rewrites files.

**What changed.** Four lines of the board's source, and the one of them the README quotes, are written as the formatter writes them (`Card { owner: by.display_name, ..found }`). The line count is unchanged. `corvid fmt --help` says the command rewrites files in place and that `--check` lists what would change and changes nothing.

**Tested.** A new test makes a project with `corvid new board`, `corvid new plain` and `corvid new site --web` and runs `corvid fmt --check` in each; with the README's example test, the formatter's tests, the help-text test and one test that serves the board, 9 pass on Linux. Before the change `corvid fmt --check` on the board's source answered "would format" and failed.

**Not tested.** The board's other served tests and the film's script were not run here; the change is spaces inside four lines. CI runs them. The website shows parts of the board's source and is a separate repository; it was not changed.

**Both tiers.** The formatter is a tool. The board's program is unchanged in meaning.
