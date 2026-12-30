# Messages that lead to the answer

From the AI testers of 30 December (readiness 1173, 1175 and 1177).

Two were the parser's. It knew `elif` and not `else if`, and it read a reserved word as a name everywhere but in a pattern. Each mistake is now reported once and read as what it means, as the parser already did for fields and locals, so nothing after it is reported.

The other three were true of most programs and not of the one in front of the person: the hint for something that cannot be called, the reason a column cannot be compared, and the currency warning for an amount that does have a rule.

The decimal page also said that a prompt with a `Decimal` needs the interpreter, which is no longer so, and the Python guide now says what to do about a function named like a Corvid word.

**Left in 1173:** a whole number too large for an `Int` is still told the range of an `Int` and not its field's own.
