### A `match` takes a grounded value apart and keeps its sources (grounded methods GM-3)

GM-1 made built-in methods work on grounded values, so `grounded_text.parse_int()` is a `Grounded<Result<Int, String>>`. A `match` could not take that apart: `Ok(n)` against a grounded value was a type error, so the sources had to be dropped before matching.

**Now:** a pattern that takes a `Grounded<T>` apart looks through the wrapper, and every name it binds is grounded by the value's sources, as a field read is (GR-1).
- `Ok(n)` on a `Grounded<Result<Int, String>>` binds `n` as a `Grounded<Int>`.
- `Doc { title, .. }` on a `Grounded<Doc>` binds `title` as a `Grounded<String>`.
- A pattern that binds the whole value (a name, `_`, `x @ ...`) binds it as it is.
- Exhaustiveness is checked on the type inside, so a missing `Err` arm is still an error.
- A destructuring statement gets the same rule, since it shares the pattern code.

**Design choice:** provenance flows into the parts of a value whichever way they are reached: a field read, a method, or a pattern. One rule, so there is no form of "reading part of a grounded value" that silently drops its sources or is refused.

**Found and fixed, older than this slice:** a literal pattern never matched a grounded value at run time, because the literal was compared with the wrapper itself. `match grounded_text.contains(word): true -> ...` compiled and then took no arm. The interpreter now looks through the wrapper for every pattern that inspects the value.

**Native code** already refuses a `match` on a grounded value by name, so nothing runs natively with the sources lost.

**Proof:**
- Checker: a strict agent returns a number bound from a grounded `Result` and a title bound by a record pattern; dropping a bound part's sources silently is refused; a missing arm is still an error.
- On SQLite and PostgreSQL: a literal `match` on a grounded `Bool` takes the right arm for each row, and a record pattern on a grounded row binds text that names its own row and no other.
