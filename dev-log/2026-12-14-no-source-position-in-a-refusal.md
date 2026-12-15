### No source position in a refusal

**Why.** A form or JSON value refused by a field's rule was answered with a `detail` that began `[0..0]`: the error's place in the source, printed by the interpreter error's own formatting. A value that came from a request has no place in the source, so it was always `0..0`, in front of the author's own message. Found 2026-12-14 while checking how to refuse blank text (market readiness item 136).

**What this change does.** The refusal's `detail` is what was refused, without the position. It begins with the field.

**Tested.** `serve_calc_rules` now holds that the detail begins with the field. The 122 tests of the forty `serve` test files that deal with rules and refusals pass.

**Not tested.** Other answers that print an interpreter error to a client were not surveyed; a route that fails while running goes through the public failure answer, which this does not touch.
