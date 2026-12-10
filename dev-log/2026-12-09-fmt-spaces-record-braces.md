### `corvid fmt` spaces the inside of a record's braces (market readiness, item 23)

**The gap.** `corvid fmt` wrote `Incident {a: 1, ..row}`. The book and the reference write `Incident { a: 1, ..row }` everywhere, so formatting a program copied from the docs changed it away from the docs.

**Decision.** One rule, the docs' rule: a record's braces are spaced inside, in a literal, an update and a pattern (`Incident { level: 2, title }`, `Incident { .. }`). A map's braces are not (`{"a": 1}`), as in the languages people bring that habit from, and empty braces stay closed (`{}`).

**How.** The formatter spaces by pairs of tokens and had one rule for every bracket. It now remembers, for each open brace, whether a name came before it, which is what makes it a record's.

**Checked the docs.** Nothing in the book, the reference or the guides needed changing: every record literal there already had the spaces. (A first count suggested 21 without; they were text inside strings, such as `"Classify {text}"`, and a first pass of the edit script touched them before I excluded strings. That pass was discarded.)

**Proof.** `record_braces_are_spaced_inside_and_map_braces_are_not` in `crates/corvid-cli/tests/fmt.rs`: a literal, an update, a pattern with fields, a rest pattern, a map and an empty map; formatting twice changes nothing; the program runs. The existing formatter test still passes.

**Not checked.** A record literal that spans several lines keeps its line breaks as written; only same-line spacing is set.
