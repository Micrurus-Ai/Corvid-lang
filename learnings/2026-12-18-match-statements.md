# Returning from a match

In the 0.2.7 draft, put `match` on its own line when every case returns. Use `-> return 0` for one line. For several lines, start a new line after the arrow, indent the work and return on every path. A name defined there belongs to that arm.

The [delivery example](../docs/book/10-agents.md#returning-from-a-match) shows both forms. The draft supports local bindings, conditions and returns using names, literals and operators. If the match itself supplies a value, keep one expression after each arrow.
