# Messages that lead to the answer

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

Five messages that sent people the wrong way now say what to do.

- **`else if`** is told once to be `elif`. It gave five errors, one of them suggesting that you rename `else`.
- **`Err(error) -> ...`** is told that `error` is a word the language keeps for itself. It also said that the block was empty, and that the next declaration was wrong.
- **`Refused(...)`** is told that only `check` makes a `Refused`, and how to give a field a rule with your own words.
- **A query on an `Option` of a choice** is told that this is not built yet, and to filter the list instead.
- **`W0501`** says how many digits an amount can have when its rule allows more than the currency shows, such as two places in yen. It said that nothing bounds them.

No program that compiled is refused, and none that was refused compiles.
