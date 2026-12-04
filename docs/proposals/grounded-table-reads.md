# Grounded reads of a grounded table

Status: proposed 2026-12-03. **Shared with frontend development:** a route or action that returns a `where` read of a grounded table changes the JSON shape a page receives, from rows to `{value, sources}`. It is built one working day after posting unless frontend development objects. Roadmap: "Ground a `where` read of a grounded table too" (embedding types E4c-1).

## The problem

A table declared `table Chunk grounded:` holds retrieved knowledge, and a `nearest` search of it returns `Grounded` results whose source is each row, so a prompt can be required to cite them. A keyword lookup does not:

```corvid
table Chunk grounded:
    key id: String
    source: String
    text: String
    meaning: Embedding<text_small>

agent by_keyword(word: String) -> List<Chunk>:
    return Chunk.where(fn (c) -> c.text.contains(word)).take(10)
```

`where` returns plain rows, so retrieved knowledge read by keyword carries no sources. A prompt citing it `strictly` cannot be satisfied, and hybrid search (B5) would lose the sources of its keyword half. This is safe, because a value without sources cannot be cited, but it is a gap in the very guarantee `grounded` declares.

The obvious fix, typing `where` and `all` on a grounded table as `List<Grounded<Chunk>>`, runs into a second gap. **Reading a field of a `Grounded` value is a compile error today.** Every maintenance loop would then need `.unwrap_discarding_sources()` just to read `chunk.source`:

```corvid
for c in Chunk.where(fn (c) -> c.source == old):
    Chunk.delete(c)          # fine: Grounded<Chunk> is accepted where Chunk is
    log(c.source)            # error today: no field on Grounded<Chunk>
```

## The design

Two changes, which only work together.

**1. A field of a grounded record is grounded by the same sources.** `c.source` on a `Grounded<Chunk>` is a `Grounded<String>` carrying `c`'s sources.
- Provenance flows into the parts of a value, as it already flows through lists (D5), so nothing is laundered.
- In ordinary code, a `Grounded<String>` is accepted where a `String` is (the existing rule), so `log(c.source)` simply works.
- Under `@grounded_pure`, that coercion is refused as it is for any grounded value, so a strict agent keeps the sources or drops them explicitly.

**2. Every read of a grounded table is grounded.**
- `where`, `all` and `get` on a `grounded` table return `Grounded` rows, each row its own source (`Chunk["doc-1@0"]`), as `nearest` does today.
- Aggregates (`count`, `sum`, `max`) stay plain numbers: a count of rows quotes no row.
- Writes take a grounded row where they take a row. The row's source is that very row, so nothing is laundered.

The roadmap item once proposed that `get` stay plain, as the program's own read for maintaining rows. With change 1 that exception is not needed, and one rule is simpler: everything read from retrieved knowledge carries its sources.

## The three tiers

- **Backend:** one rule, "a grounded table's rows are sources", holds for every read path, and hybrid search keeps the sources of both halves.
- **Frontend:** a page that receives a `where` read of a grounded table receives `{value, sources}` for each row, the shape every grounded value and every `nearest` result already has. That is a change for any page that reads such a route today.
- **AI:** a prompt can cite keyword-retrieved rows `strictly`, so an assistant's answers from a keyword lookup are checked against their sources like answers from a search by meaning.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Ground only `where` and `all`, keep `get` plain | Two rules for one table, and still `.unwrap_discarding_sources()` for every field read without change 1. |
| A separate grounded read, such as `Chunk.where_grounded(...)` | A second way to say the same thing, and the plain one would quietly drop the sources the table declares. |
| Leave reads plain and ground only at the prompt boundary | The type would no longer say what the value is, and a strict prompt could not tell retrieved text from model text. |

## Slices

- [x] GR-1, built 2026-12-04 after a working day without objection. The checker types `record.field` on a `Grounded<Record>` as `Grounded<Field>` (a field that is itself grounded keeps one wrapper); the interpreter wraps the field with the record's sources and confidence (`read_field`); native code reads the field from the record as before and attaches the record's attestation to it through `corvid_grounded_field_of`, by pointer for a string or heap value and as the last scalar for a number, so a grounded string field can be joined natively, which needs its attestation. Tests: `a_field_read_from_a_grounded_result_keeps_its_row_as_source` (each text read from a search result keeps its row as source on SQLite and PostgreSQL, a prompt citing those texts strictly answers, and one quoting none is refused), `a_field_of_a_grounded_record_is_grounded`, `a_grounded_field_reads_as_plain_in_ordinary_code`, `a_strict_agent_refuses_dropping_a_grounded_fields_sources`, `native_fields_of_a_grounded_record_carry_its_sources`.
- [ ] GR-2. `where`, `all` and `get` on a grounded table return grounded rows; aggregates stay plain; writes accept grounded rows. The contract and the TypeScript client show `{value, sources}` for such reads. Tests: a keyword lookup cites strictly; hybrid search keeps both halves' sources; maintenance loops compile unchanged.

## Non-scope

- Grounding the reads of a table not declared `grounded`. A program's own records are not retrieved knowledge.
- Field-level sources, such as one source per column. The row is the source.
