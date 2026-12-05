### Native code matches on a number, a boolean and a text

A `match` compiled natively only when its subject was an option, a result or a record. `match count:` with literal arms was refused ("this match requires the interpreter"), so a program that used one ran on the interpreter only. Found on 2026-12-05 while finishing grounded numbers: it was the real reason a `match` on a grounded number could not be native.

**What compiles natively now:**
- A subject of type `Int`, `Bool` or `String`.
- A literal pattern of those types, at the top (`0 -> ...`, `"urgent" -> ...`) or inside another pattern (`Some(0) -> ...`).

**How:** a whole number and a boolean are compared by their bits. A text is compared by the runtime's own text comparison, which reads both sides and takes neither, so the subject is still owned by whoever owned it.

**Found and fixed on the way:** the lowering released the subject after the arms whenever it was a computed value, whatever its type. That was right for the heap subjects it accepted before. With a number as subject it would have released a number as if it were a pointer. It now releases only a reference-counted subject.

**One list, two readers.** The subject types and the literal patterns are listed in `result_match::supports_match`, which the lowering and the native-ability scan both ask.

**Still refused by name:** a `match` on a grounded number, a `Float` subject, and literals of the text-held types (`Decimal`, durations). On the roadmap.

**Proof:** one program runs on both tiers: a `match` on a whole number with a negative literal and a wildcard, on a boolean, on a computed text with a binding arm, and on an option with a literal inside `Some`. The native run counts leaks.
