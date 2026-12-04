# 2026-12-04: a keyword lookup of retrieved knowledge keeps its sources

Every row read from a table declared `grounded` is now grounded, with the row as its source. Before, only a `nearest` search was.

```corvid
table Chunk grounded:
    key id: String
    source: String
    text: String

agent by_keyword(word: String) -> List<Grounded<Chunk>>:
    return Chunk.where(fn (c) -> c.source == word).take(10)

prompt answer(question: String, found: List<Grounded<Chunk>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} from {found}"
```

- `where` and `all` give `List<Grounded<Chunk>>`, `get` gives `Option<Grounded<Chunk>>`, and `by_key` gives a map of grounded rows. A count, a sum and a list of keys stay plain.
- A grounded table no longer needs an embedding column (`E0258` is retired).
- Code that maintains the table is unchanged: `row.source` reads as a plain value, `Chunk.delete(row)` takes the grounded row, and `Chunk { source: new, ..row }` builds a new row from it.
- A route declared `List<Grounded<Chunk>>` sends each row as `{"value": ..., "sources": [...]}`. Declared `List<Chunk>`, it sends plain rows as before.
- In a `@grounded_pure` agent, a `match` with one grounded arm and one plain arm is now refused, because it drops the grounded arm's sources.
