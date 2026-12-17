### Run some tests by name

**Why.** A tester could not run one test (readiness item 179). The testing chapter had shown `corvid test --filter refund`, a flag that never existed, and `corvid test --help` opened with older verification targets.

**What changed.** `corvid test --only <text>` runs the tests whose names contain the text. The run ends with "ran 2 of 3 tests: those with `doubles` in their name". A text no test has fails the run and lists the tests the file declares, so a typing mistake is never a green run of nothing. The help now opens with how to run a project's tests, a file's tests and some of them; the older targets follow. The testing chapter and the command reference show the flag.

**Choices.**
- *The word.* `--only`, beside the `--only-prompt` and `--only-tool` the command already has for recorded runs. `--filter` is what other tools use and says less: a reader cannot tell whether it keeps or removes. A bare `corvid test <name>` was not possible: the first argument is the file.
- *What matches.* Text contained in the name, exactly as typed. A whole name runs one test. No patterns: the common case is a word.
- *Evals.* A narrowed run leaves the file's evals out and neither compares nor writes their baseline, and says so. A baseline is a statement about all of a file's evals; comparing some would report the rest as removed. `--only` with `--update-baseline` is refused by the command line. Running some evals by name is not built; it goes on the readiness list with this item's tick.

**Tested.** A new test file drives the command: the whole file fails on its third test; `--only doubles` runs two, passes and says "ran 2 of 3"; a whole name runs one; a text no test has fails and lists the tests; the help shows the flag before the older targets. A file with an eval: the narrowed run leaves it out, says so, and `--only` with `--update-baseline` is refused. With the tests that hold help text and the command reference, 13 tests. On Linux.

**Not tested.** The rest of the workspace's tests locally; CI runs them. The new tests were written with the change; before it the flag did not exist.

**Both tiers.** `corvid test` is a tool that runs a program's tests on the interpreter; it has no native half.
