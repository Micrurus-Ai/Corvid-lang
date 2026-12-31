# A message counts in words and shows what differs

When a test's `assert a == b` fails and the two sides look the same, the characters the eye cannot tell are written by their number, such as `\u{a0}` for the no-break space that `format_currency` writes. `corvid check` ends with `1 error found.` or `2 errors found.`
