### `corvid new --help` says what the name `board` makes

**Why.** A tester found that `corvid new --help` listed `<NAME>`, `--web` and `--with-python-tools`, and that only the README said the name `board` makes the board application (readiness item 184).

**What changed.** The help's description says that `corvid new board` makes a whole application to start from (a board of cards with pages, stored data, sign-in and an assistant, in one file) and that any other name makes a small project. The `<NAME>` argument says the same in a line. The command itself is unchanged.

**Tested.** A new test, `help_names_the_board_starter`, reads `corvid new --help` and `corvid new -h`; with the tests that hold all help text and the command reference, 7 tests pass on Linux. The help was read by eye.

**Not tested.** The new test was not run against the old help; the old text, without the word, is quoted in the tester's report.

**Both tiers.** A tool's help; it has no native half.
