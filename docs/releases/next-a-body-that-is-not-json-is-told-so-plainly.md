# A body that is not JSON is told so plainly

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

The `detail` of an `invalid_json` answer, on `corvid serve` and on a built server, and the line `corvid act --json` prints for text that is not JSON.

| Sent | `detail` before | `detail` now |
| --- | --- | --- |
| `{name:"Ada"}` | `key must be a string at line 1 column 2` | `The body is not JSON: it stops being JSON at line 1, column 2.` |
| `{"name":"Ada",` | `EOF while parsing a value at line 1 column 14` | `The body is not JSON: it ends early, at line 1, column 14.` |
| `hello` | `expected value at line 1 column 1` | `The body is not JSON: it stops being JSON at line 1, column 1.` |
| nothing, or only spaces | `EOF while parsing a value at line 1 column 0` | `The body is not JSON: nothing was sent.` |

`corvid act --json '{"level":1.5,'` printed ``error: `--json` is not JSON: EOF while parsing a value at line 1 column 13`` and now prints ``error: `--json` is not JSON: it ends early, at line 1, column 13``.

## What did not change

The status is `400` and `error` is `invalid_json`. The line and the column are the ones the answer named before. What `T.from_json` gives in a `JsonError` for text that is not JSON ("text that ends early, at line 1, column 5") is unchanged.

## If your code read the words

`detail` is a sentence for a person, and [what may change](../stability.md) says such words may be reworded. Read `error`.
