# A message counts in words and shows what differs

## Fixed

- **A failed test shows a difference nobody can see.** `"12,50\u{a0}€"` and `"12,50 €"` were printed as the same text. When two sides look the same, the characters that differ are written by their number.
- **`corvid check` and `corvid build` end with `1 error found.` or `2 warnings.`,** where they wrote `1 error(s) found.` A script that looks for the old words should go by the exit status, or by `corvid check`'s own codes.
- **`corvid migrate plan` no longer speaks of rows a table may not have.**
