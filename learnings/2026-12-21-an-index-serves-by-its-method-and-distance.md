# An approximate index you wrote yourself counts, if it ranks by cosine distance

A `searched approximately` column needs pgvector's HNSW index with cosine distance. Corvid used to look for that index only under the name it gives it (`Passage_near_meaning`). Now an index you wrote under your own name counts too:

```sql
CREATE INDEX passages_by_meaning ON "Passage" USING hnsw ("meaning" vector_cosine_ops);
```

What to know:

- **The distance must be cosine.** `nearest` ranks by cosine distance, so an index built with `vector_l2_ops` or `vector_ip_ops`, or an IVFFlat index, does not serve it. The start check says the column has no approximate index.
- **A lookup needs an ordinary index.** For the queries in your program, Corvid counts a B-tree index (the default kind) on the right columns. A hash or GIN index does not count, and neither does one whose key uses another collation or operator class, such as `COLLATE NOCASE` or `text_pattern_ops`, because it orders rows differently.
