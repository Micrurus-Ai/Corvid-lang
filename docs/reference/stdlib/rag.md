# `std/rag` — governed retrieval

The fifth executing stdlib surface (after io, http,
db+json, and time+random): retrieval that composes with the moat —
path-confined indexes, effect-tagged calls, honest `Result`
returns, provenance on every retrieved chunk, and trace/replay
substitution like every other executing tool.

> **Retired.** `rag_ingest`, `rag_search` and `rag_search_keywords` are
> `@retired`: each call is a warning (`W0210`) naming its replacement. Use
> a typed table instead, `table Chunk grounded:` with an
> `Embedding<model>` column, filled with `text.chunks(size)` and searched
> with `nearest` (see [search by meaning](../tables.md#search-by-meaning)).
> The model is then in the type, each result keeps its sources, and the
> `[rag]` setting is not needed. They will be removed one release after
> this one.

## Tools

```corvid-fragment
public tool rag_ingest(index_path: String, doc_id: String, source: String, text: String, chunk_chars: Int) -> Result<Int, String> uses rag_write
public tool rag_search(index_path: String, query: String, limit: Int) -> Result<List<RagChunkEnvelope>, String> uses rag_read
public tool rag_search_keywords(index_path: String, query: String, limit: Int) -> Result<List<RagChunkEnvelope>, String> uses rag_read
```

- `rag_ingest` chunks `text` into `chunk_chars`-sized windows
  (20% overlap), stores the document + chunks in a SQLite index at
  `index_path`, and embeds every chunk when an embedder is
  configured. Returns the chunk count.
- `rag_search` returns the `limit` chunks closest in meaning to the
  query, by cosine similarity over embeddings. It needs a `[rag]`
  embedder: without one it returns `Err`, naming the setting and
  `rag_search_keywords`, rather than answering with word matching.
- `rag_search_keywords` returns the `limit` chunks that share the most
  words with the query, and needs no embedder.
- Every retrieved chunk carries its `provenance_key` and an
  `effect_meta` envelope.

For new code, a typed table is the stronger path: an
`Embedding<text_small>` column and `Table.nearest(...)` keep the model
in the type, so searching with another model's embedding is a compile
error, and a stored vector another model made is refused when read. See
[tables](../tables.md#search-by-meaning). `std/rag`'s index and the
`[rag]` setting will be retired in its favor, with a migration note.

## Your own retrieval table

`text.chunks(size)` cuts a text into the same pieces `rag_ingest` makes,
each a `TextChunk` with its `text` and its `start` and `end` in the
original, in characters. Fill a typed table with them and search it with
`nearest`:

```corvid
effect embedding_call:
    cost: $0.00002

model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 1536
    effects: embedding_call

database notes:
    engine: sqlite
    location: "notes.sqlite"

table Chunk:
    key id: String
    source: String
    text: String
    start: Int
    meaning: Embedding<text_small>

agent remember(source: String, document: String) -> Int:
    added = 0
    for piece in document.chunks(800):
        id = source + "#" + piece.start.to_string()
        added = added + match Chunk.insert(Chunk(id, source, piece.text, piece.start, text_small.embed(piece.text))):
            Ok(_) -> 1
            Err(_) -> 0
    return added

agent closest(question: String) -> List<Ranked<Chunk>>:
    return Chunk.nearest(c -> c.meaning, text_small.embed(question)).take(5)
```

- A chunk is at most `size` characters. It ends at a sentence or word
  boundary where one is near, and overlaps the next by a fifth of `size`,
  so a sentence cut at a boundary is still found whole.
- `chunks` is a pure built-in method: no effect, and a replay gives the
  same chunks. A size below 1 stops the program with a message, as
  `split("")` does.
- `start` keeps each chunk's place, so an answer can cite the passage it
  came from.
- `chunks` runs in native builds too, through the same chunker, so a
  compiled program gets the same chunks and the same message for a size
  below 1.

## Updating a document

Use the same `doc_id` when a source changes. For example, `rag_ingest("index.sqlite", "guide", "guide.txt", text, 800)` replaces all passages and embeddings for the guide. If embedding or writing fails, the call returns `Err(message)` and the previous version remains searchable. Passing empty text clears that document's passages and returns `Ok(0)`.

Each search result includes the source, passage text and a provenance key. Its character offsets start at zero and exclude the end position. For example, a four-character passage starting at zero has offsets 0 and 4 even when a character takes multiple UTF-8 bytes.

## Governance

- **Paths**: `index_path` resolves through the same `[io] root`
  policy as file I/O — fails closed when unconfigured, rejects
  traversal and absolute escapes. A retrieval index is a file the
  program writes; it gets the same confinement.
- **Failures** are `Err` values, never traps: missing index,
  malformed arguments (`chunk_chars < 1`, `limit < 1`), embedder
  errors, and path-policy rejections all return
  `Result::Err(message)`.
- **Replay**: `rag_ingest`/`rag_search` calls are recorded as
  ordinary tool events; Substitute-mode replay returns the
  recorded result — the embedder never fires and the index is
  never touched on replay.

## Embedding configuration

`corvid.toml`:

```toml
[rag]
embedder = "openai"          # or "ollama"
model = "text-embedding-3-small"
# endpoint = "http://localhost:11434"   # ollama only
```

`embedder = "openai"` reads `OPENAI_API_KEY` from the environment.
`embedder = "ollama"` calls `endpoint`, or without one the server
`OLLAMA_BASE_URL` names, or this computer.
With no `[rag]` table, `rag_search` returns `Err` and
`rag_search_keywords` still works: a search by meaning is never
silently answered by word matching.

## Provenance note (v1 scope)

`rag_read` deliberately does **not** carry `data: grounded`: the
`Grounded<T>` wrapper at an import boundary depends on the
cross-module provenance-composition work tracked in the post-v1.0
roadmap. Provenance travels EXPLICITLY instead — every chunk's
`provenance_key` and `effect_meta` are ordinary values your
program can check (`chunk_is_grounded`), thread, and assert on.
