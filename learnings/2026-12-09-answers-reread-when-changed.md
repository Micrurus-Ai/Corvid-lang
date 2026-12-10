# 2026-12-09: edit an answers file while the server runs

`corvid serve` used to keep a prompt's recorded answers from the first time the prompt was asked, so a new answer needed a restart. Now a prompt's `answers/<prompt>.jsonl` is read again whenever it has changed. Add or edit a line, reload the page, and the next call uses it.

This holds for every command that answers from files, with nothing to turn on. See the [recorded answers reference](../docs/reference/recorded-answers.md).
