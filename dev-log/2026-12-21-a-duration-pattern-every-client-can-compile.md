# A time span's and bytes' patterns every client can compile

Found while building `at_most_places` (#1075), which fixed the same mistake in the `Decimal` pattern a form carries: a pattern with a bare `-` in a character class, `[+-]`, is a syntax error when compiled with the regular expression `v` flag, the way a browser compiles an HTML `pattern`.

Two more patterns a published schema carries had it: `Duration`'s sign (`^[+-]?PT…`) and `Bytes`' alphabet (`^[A-Za-z0-9_-]*={0,2}$`). Neither is drawn on a form today, so no browser dropped them; but a page's own script, or an assistant's tool that checks an answer against the schema before sending it, compiling with `v` would throw on them. Both are written with the `-` escaped, `[+\-]` and `[A-Za-z0-9_\-]`, which is the same set under the `u` flag, under `v`, in a JSON Schema validator and in the `regex` crate.

**The test.** `no_pattern_a_schema_publishes_has_a_bare_hyphen_in_a_class` reads every text-scalar schema and checks each pattern it carries with the check #1075 added for form patterns. It failed on `Duration` before the fix. The model constraint test, which holds that the constrained decoder reads the published patterns, has the new text and now also holds that `-PT1S` and `+PT0S` still pass.

**By hand.** Both new patterns compiled under `u` and `v` in V8 (Node 22), and matched `3q2-7w` but not `a+b`, `-PT1S`, `+PT0S` and `PT1H30M` but not `P1D`.

**Filed.** Item 239: a field's `shown as` label replaces the rule in words in its schema's description.

## Tested

- Seen failing first: the new schema-pattern test, on `Duration`.
- `corvid-public-json`, `corvid-models` and `corvid-abi` lib tests (195), all passing.

## Not tested

- No other suite; the published schema text changes by one backslash in each pattern, and no test outside these two crates holds those patterns' text (searched).
- Both engines: nothing runs differently; the two constants are read by both servers alike.
