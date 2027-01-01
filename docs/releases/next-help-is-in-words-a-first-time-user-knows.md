# Help is in words a first-time user knows

## New

- **`corvid test --from-traces DIR` finds each trace's program by itself,** as `corvid replay` does, so `--from-traces-source` is needed only for a trace that does not name one. Recorded runs of several programs can be one suite.

## Fixed

- **The help of `replay`, `test`, `trace-diff`, `deploy tailor`, `connectors verify-webhook` and others says what each does in plain words.** It spoke of "counterfactual replay" and of names from Corvid's own source, and said `corvid replay` needs `--source`, which it had not for some time. No command or flag changed.
- **A trace replaced with `corvid test --from-traces --promote` keeps the texts over 64 KB, such as pictures, that are stored beside it.** They were left behind, and the new trace could not be read. If you have such a trace, record it again.
