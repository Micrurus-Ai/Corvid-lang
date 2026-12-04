### A field of a grounded record keeps the record's sources (grounded reads GR-1)

Reading a field of a `Grounded` value was a compile error, so a grounded search result's text could be cited only as part of the whole result, and the next slice, grounding every read of a grounded table (GR-2), would have forced `.unwrap_discarding_sources()` on every maintenance loop.

**Now:** `result.item.text` on a `Grounded<Ranked<Chunk>>` is a `Grounded<String>` carrying the result's sources, on both tiers:
- **The checker** types a field of `Grounded<T>` as `Grounded<Field>`. A field that is itself grounded keeps one wrapper, not two.
- **Ordinary code** reads the field as a plain value through the existing coercion, so `log(c.source)` works. An agent marked `@grounded_pure` must keep it grounded or drop the sources explicitly.
- **The interpreter** wraps the field with the record's sources and confidence.
- **Native code** represents a grounded record as the record itself. It reads the field as before, then attaches the record's attestation to the field through one runtime hook, `corvid_grounded_field_of`: by pointer for a string or heap value, as the last scalar for a number or boolean. Without it, joining a grounded string field with `+` natively would fail, because a grounded string join needs its operand's attestation.

**Design choice:** provenance flows into the parts of a value as it already flows through lists (D5), so nothing is laundered and no new syntax is needed. The alternative, keeping field reads an error and asking for an explicit unwrap, would make every read of retrieved knowledge either noisy or sourceless.

**Proof:**
- On SQLite and PostgreSQL, each text read from a search result keeps its row as its source. A prompt citing those texts strictly answers, and an answer quoting none of them is refused.
- Checker tests cover the grounded field type, the plain read in ordinary code, and the strict agent's refusal.
- A native binary joins a grounded record's string field and compares its number field.

**Found and filed:** a built-in method on a grounded value, such as `doc.pages.to_string()`, is refused as an unknown method, so it can only be called after the sources are dropped. On the roadmap: a pure method on `Grounded<T>` reads `T` and its result keeps the sources, as an operator's already does.

**Next:** GR-2, every read of a grounded table grounded.
