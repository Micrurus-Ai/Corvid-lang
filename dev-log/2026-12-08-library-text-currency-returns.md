### A text or currency failure inside a library returns to its host (LF-3c)

A text `split` by an empty separator, `chunks` smaller than one character, and `format_currency` on an amount with more digits than the currency shows each stopped the program in the runtime, which inside a library call ended the host. Each now returns `CORVID_CALL_RUNTIME_ERROR` with the runtime's message, and the next call works.

**How:**
- The outage plan counts `split` and `chunks` as able to fail in a library build, so the expansion hoists each with the slot test after it. `format_currency` is a Decimal method and was already hoisted.
- The runtime entry points hold their failure through `hold_runtime_error`, the same test of the `corvid_runtime_may_hold` byte that the Decimal and time entry points use. While held they return a value nobody reads: an empty list, or an empty String for `format_currency`.
- A byte string's length past the Int range holds too, for completeness, though no real input reaches it.

**Found and strengthened:** `chunks` with a size below 1 went through the regex helper `checked`, which aborts because a bad regex pattern is a compiler bug. A size below 1 is bad input, so a binary now stops with the standard `corvid: runtime error:` line and exit code 1, as the interpreter does, instead of an abort.

**Not changed:** regex entry points still abort. The checker validated every pattern with the same parser, so a failure there is a compiler bug and stays loud.

**Proof:** `a_text_or_currency_failure_inside_a_library_returns_a_runtime_error`: `"a,b".split("")`, `"some text".chunks(0)` and a `format_currency` of `3.015` each return the error, then `3`, `1` and `$3.02` come back on the next calls. `cdylib_catalog`, native parity, the runtime and native codegen unit tests, and the driver's text tests pass.
