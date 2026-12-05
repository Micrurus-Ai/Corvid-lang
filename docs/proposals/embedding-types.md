# Embeddings that know their model

**Status:** proposed 2026-11-29. One grammar addition, a string value in a model field; posted to frontend development as item 13 of the [review brief](frontend-review-2026-11-27.md).
**Owner:** AI (Mac session), launch track C, step 12.
**Roadmap:** "Embedding types with model identity" in [backend-ai-roadmap](../backend-ai-roadmap.md); retrieval in [ml-ecosystem](../ml-ecosystem.md).

## The problem

An embedding is a list of numbers that only means something next to embeddings from the same model. Two models can even produce vectors of the same length whose numbers mean different things: OpenAI's `text-embedding-3-small` and a 1,536-dimension open model both give 1,536 floats. Search an index built with one using a query embedded by the other, and every result is wrong, with no error anywhere.

Corvid's retrieval module today (`std/rag.cor`) has that failure in two forms:
- The embedder is chosen in `corvid.toml` (`[rag] embedder`), so changing it silently searches old vectors with new ones.
- With no embedder configured, `rag_search` falls back to keyword search. That is degrading, which the narrowing law refuses: a program asked for meaning and got word matches.

Python and TypeScript libraries have the same failure: a vector store holds `float[]`, and the model is a string in a config file.

## The design

```corvid
effect embedding_call:
    cost: $0.00002

model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 1536
    effects: embedding_call

table Passage:
    key id: String
    text: String
    meaning: Embedding<text_small>

agent remember(id: String, text: String) -> Result<Passage, Conflict<Passage>>:
    return Passage.insert(Passage(id, text, text_small.embed(text)))

agent closest(question: String) -> List<Ranked<Passage>>:
    return Passage.nearest(fn (p) -> p.meaning, text_small.embed(question)).take(5)
```

- **`Embedding<model>` is a type that names its model.** The argument is a declared `model` (or a model the program imports, below). `Embedding<text_small>` and `Embedding<other>` are different types even when both have 1,536 dimensions, so searching `Passage.meaning` with `other.embed(question)` is a compile error naming both models. There is no conversion between them, because none is meaningful.
- **The model says exactly which model it is.** `provider:` and `name:` pin the provider's model, because the vectors are only comparable with vectors from that exact model; changing either is a change to the data's meaning, so it belongs in the source, not in `corvid.toml`. A model field's value may now be a string, for `name:` (the only grammar addition: `dimension_value` gains `STRING`).
- **`embeds: N` makes a model an embedding model** and states its dimension. The provider's answer is checked against it on every call; a vector of another length fails the call by name, never stored.
- **A model names its effects with `effects:`,** as `import model "<file>" ... effects:` already does: `effects: embedding_call`, an effect the program declares. Decided 2026-11-30: a `model` block had no effects, so nothing said what an `embed()` call costs. Each call is charged the model's effects. Calling `embed` on a model that names none is refused by name (`E0243`), with or without `@budget`: what a call costs is a consequential choice, so it is declared, never assumed to be nothing.
- **`model.embed(text)` returns `Embedding<model>`.** It is a model call like a prompt: traced, replayed from its trace, charged to `@budget` by the model's effects, and routed to the provider the model names, as prompts are today (OpenAI and Ollama embeddings are already implemented in the runtime).
- **`Table.nearest(fn (row) -> row.column, query)`** returns the rows closest to `query`, by cosine similarity, as a query that may continue with `.where(...)` first and `.take(n)` after, like every table query. It is a compile error unless the column is an `Embedding<m>` and the query is an `Embedding<m>` of the same `m`.
- **Each result says how close it is:** the query yields `Ranked<Passage>`, a compiler-known record of the row (`item`) and its cosine similarity (`score`, from -1 to 1). A page shows the score beside each result, and a program keeps only strong matches with an ordinary filter (`found.filter(fn (r) -> r.score >= 0.8)`). `Ranked<T>` is the same shape a reranker returns (AI breadth B4), so search and reranking hand a page one thing. Added 2026-11-30, after frontend's review noted that a similarity view displays ranked results.
- **Exact unless declared otherwise.** On SQLite the search is exact. On PostgreSQL the column is a pgvector `vector(N)`, and the search is exact too unless the field says `meaning: Embedding<text_small> searched approximately`, which plans an HNSW index through `corvid migrate plan`, as every other index is planned. Approximate search returns different rows from exact search at the margin, so it is written in the source, never chosen for the author.
- **A local model embeds too.** `import model "models/minilm" as minilm` on a sentence-embedding folder (an ONNX model and its `tokenizer.json`) gives `minilm.embed(text) -> Embedding<minilm>`, its dimension read from the file. This composes with native model inference; it is a later step.
- **No public JSON form.** An embedding's numbers mean nothing outside its model, and a row of them is kilobytes. An `Embedding` field is left out of the application contract and of route and action payloads, as a `Secret` is; `to_json()` on one is refused with a hint to send the text instead. A program that must export vectors converts explicitly: `meaning.values() -> List<Float>`.

## Across the tiers

- **Backend:** a retrieval index is an ordinary table, migrated, replayed and audited like the others, and the model that made its vectors is part of its type. Changing the model is a type change: every query and every insert that uses the old one points at the line.
- **Frontend:** nothing new to render. A search action returns rows whose public fields the page already knows; the embedding column is never sent.
- **AI:** an assistant searches through a declared action (`closest(question)`), so what it may search, at what cost, is declared in source. It can never mix models, because the action's types do not allow it.

## Alternatives considered

- **`Vector<1536>`, a dimension only.** Simpler, but it is exactly the failure above: two models with the same dimension type-check together.
- **A string tag, `Embedding<"text-embedding-3-small">`.** A typo makes a new, empty type, and the provider and dimension are not attached to it. Naming a declared model gives one place for the provider, the dimension and the effects.
- **The embedder in `corvid.toml`, as today.** A deployment-level choice cannot be checked against the queries that depend on it. The model is a property of the data, so it belongs in the type.
- **Approximate search by default on PostgreSQL.** Faster at scale, and what most vector stores do. But it returns different results than the author tested against, silently; declaring it costs four words.

## Steps

- [x] E1. A string value in a model field (`name: "text-embedding-3-small"`), `provider:`, `Embedding<model>`, `embeds: N`, and `model.embed(text)` for OpenAI and Ollama models through the existing embedders: typed, traced, replayed, budgeted, the dimension checked. `Embedding` has no public JSON form.
  - [x] E1a. The quoted name a model field takes: the parser already read it; the grammar now says so (2026-11-30).
  - [x] E1b. `provider:` and `name:` route a declared model to its provider with the provider's id (2026-11-30).
  - [x] E1c-1. `Embedding<model>`, typed by the model and its `embeds: N`; `effects:` on a model; no public JSON form; left out of the contract (2026-11-30).
  - [x] E1c-2. `model.embed(text)` and `meaning.values()`, checked, with `@budget` charged the model's effects (2026-11-30).
  - [x] E1c-3. The call through OpenAI and Ollama's embedders: traced as a model call, replayed and differentially replayed, the dimension checked against the answer (2026-11-30). Interpreter only; native and WebAssembly builds run such a program on the interpreter.
- [x] E2. An `Embedding<m>` table column on SQLite and `Table.nearest(...)`, exact, with the model check (2026-11-30).
  - [x] E2a. `Ranked<T>`: the item and its `score`, one `{item, score}` shape in every tier and client. Only a search or a reranker makes one: no constructor, no `from_json`, and `E0252` refuses one as a prompt's result, a table column or a store field (2026-11-30).
  - [x] E2b. An `Embedding<m>` column SQLite stores (2026-11-30). The declared type carries the dimension, `EMBEDDING BLOB(1536)`, and each value starts with the identity of the model that made it, the same identity a trace records; a value another model made, or of another length, is refused by name when read. A dimension change is refused by the migration planner (embed the text into a new column). Only as a column of its own (`E0253`); PostgreSQL waits for E3.
  - [x] E2c. `Table.nearest(...)`, exact cosine, composing with `.where` and `.take` (2026-11-30). `nearest` takes the place of `order_by`; an optional embedding column ranks the rows that have one; a page receives `{item, score}` with the row's embedding fields left out. Exact search reads the candidates into memory, a narrowing the roadmap schedules to widen.
- [x] E3. PostgreSQL with pgvector, exact, and `searched approximately` planning an HNSW index (2026-11-30).
  - [x] E3a. PostgreSQL, exact (2026-11-30): the column is a `corvid_embedding_<dimension>` domain over `bytea` holding the SQLite stored form, checked by the database; ranking is the interpreter's, as on SQLite.
  - [x] E3b. pgvector's `vector(N)`, ranking in the database, and `searched approximately` planning an HNSW index (2026-11-30).
- [ ] E4. `std/rag.cor` moves onto tables. E4a done 2026-11-30: `rag_search` without an embedder returns `Err` naming the fix, and `rag_search_keywords` is word matching asked for by name. Remaining: `rag_search` without an embedder is refused by name instead of falling back to keyword search, and the `[rag] embedder` setting is retired in favor of the model in the type, with a migration note.
- [x] E5. Local sentence-embedding models through `import model` (2026-12-01): see [E5](#e5-embeddings-from-a-local-model).
- [x] E6. Docs, tour, invention entry ("Embeddings that know their model"): `corvid tour --topic embeddings`, the catalog entry, the proof-matrix row and the README row (2026-11-30). Updated as E4c and E5 land.

## E3b: pgvector on PostgreSQL

E3a stores an embedding on PostgreSQL as Corvid's own bytes and ranks every candidate row in the interpreter. That is exact on any table, but every row crosses the network to be scored. E3b keeps the same results and moves the work into the database.

```corvid
table Chunk:
    key id: String
    text: String
    meaning: Embedding<text_small> searched approximately
```

- **The column is pgvector's `vector(N)`.** `corvid migrate plan` begins with `CREATE EXTENSION IF NOT EXISTS vector`, so a database without pgvector is told by name when the migration runs. Nothing is created behind the author's back at run time.
- **The model is recorded on the column.** A `vector` value has no room for E2b's per-value identity, so the column carries it in its comment: `corvid embedding <identity>`. It is written when the table is created and checked when the program first uses the table. A column made for another model is refused by name, as a row is on SQLite, before any search runs.
- **The database ranks.** `nearest` becomes `ORDER BY meaning <=> $1, <key>` with the `where` and `take` in the same query, so only the best rows cross the network. Each result's `score` is computed by Corvid from the returned vector, with the same formula on both engines, so a page shows the same number whichever engine answered. pgvector computes cosine distance in 64-bit floats, as Corvid does.
- **Exact by default.** With no index on the column, PostgreSQL scores every candidate, which is the same result E3a gives.
- **`searched approximately` plans an HNSW index.** `corvid migrate plan` adds `CREATE INDEX ... USING hnsw (meaning vector_cosine_ops)`, and PostgreSQL then uses it, so a search over millions of rows is fast. It can return different rows from an exact search at the margin, which is why it is written in the source and never chosen for the author. On SQLite there is no index to build, so `searched approximately` is refused there by name rather than quietly searched exactly.
- **No move from E3a's form.** E3a's `corvid_embedding_N` columns were on main for a few hours and never released, so no migration from them is planned; the planner refuses one as a type Corvid does not create.

Steps:
- [x] E3b-1. The `vector(N)` column, the extension in the migration, and the model in the column's comment, checked once a run before the table is used (2026-11-30).
- [x] E3b-2. `nearest` ranked by the database, with scores computed by Corvid (2026-11-30).
- [x] E3b-3. `searched approximately`: the grammar (shared, approved in review item 13), the HNSW index in the migration plan, and the refusal on SQLite (`E0257`) (2026-11-30).

Alternatives considered:
- **Keep E3a's bytes and rank in the interpreter.** Exact and simple, but every row crosses the network; it does not scale past tens of thousands of rows.
- **The model in a Corvid metadata table.** One more table to keep in step; the column comment travels with the column through dumps and renames.
- **Scores from the database.** Simpler, but a page could show a different score for the same row depending on the engine.

## E4b: cutting text into chunks (built 2026-11-30)

A program fills its own table, so it needs to cut a document into pieces small enough to embed. Today only `rag_ingest` can, inside its own index.

```corvid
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
        match Chunk.insert(Chunk(id, source, piece.text, piece.start, text_small.embed(piece.text))):
            Ok(_) -> added = added + 1
            Err(_) -> pass
    return added
```

- **`text.chunks(size)` is a built-in `String` method**, pure like every built-in method, so replay stays deterministic and no effect is declared for it. It returns `List<TextChunk>`. A `TextChunk` is a compiler-known record of `text`, and its `start` and `end` in the original text, counted in characters as `find_regex` counts them. A chunk can then be cited back to its place in the source.
- **The same windows `rag_ingest` makes:** at most `size` characters, ending at a sentence or word boundary where one is near, with a fifth of `size` overlapping the next chunk so a sentence cut at a boundary is still found whole. It is the runtime's chunker, called by both, so the two never disagree.
- **A size below 1 traps by name**, as `split("")` does: there is no sensible chunk of zero characters.

Alternatives considered:
- **A library tool, `rag_chunks(text, size)`.** Every tool declares an effect and is traced, but chunking has no effect. A built-in method says so.
- **`List<String>`.** Simpler, but it loses where each piece came from, which a cited answer needs.
- **Fixed windows with no overlap,** as Rust's `chunks` does. Easy to explain, but a sentence split across two windows is found in neither.

## E4c: retiring the old index, without losing a guarantee

`std/rag`'s `rag_ingest` and `rag_search` keep their own SQLite index, with the embedder chosen in `corvid.toml`. Typed tables with `nearest` now do the same job with the model in the type. But the old tools give a guarantee the table search does not have yet: every retrieved chunk carries a provenance key, which is what "Governed Retrieval" (README, invention catalog) advertises. Retiring the old tools first would lose it. So the order is:

- [x] **E4c-1. Provenance on a table search.** A table that holds retrieved knowledge says so, and a search of it returns grounded results:

  ```corvid
  table Chunk grounded:
      key id: String
      source: String
      text: String
      meaning: Embedding<text_small>

  agent closest(question: String) -> List<Grounded<Ranked<Chunk>>>:
      return Chunk.nearest(fn (c) -> c.meaning, text_small.embed(question)).take(5)
  ```

  Each result is `Grounded`, with the row's key as its source, so a prompt that answers from it can be required to cite it (`@grounded`), exactly as with a `data: grounded` tool today. Declared, never inferred: a table is a grounded source only when its declaration says so. Shared grammar, so it goes to frontend review first.

  **Built 2026-11-30**, after frontend agreed (review item 17): `table Chunk grounded:` and `table Chunk grounded in library:`, with the `{ value, sources }` shape kept and the table and row key as the source's identity.
  - Each source is named `Chunk["doc-1@0"]`: the table, then the key as public JSON, the same text the live feed and pages use for a row. It is a `retrieval` source, so `cites` and the provenance analysis treat it as any retrieved value.
  - Only `nearest` grounds its results. `get`, `where` and the writes return the rows themselves, because they are how the program maintains its own records. A value without sources can never be cited, so this can only leave something unclaimed, never claim it. Grounding a `where` read too is filed on the roadmap, for hybrid search (B5).
  - `TableQuery::yields_grounded` answers whether a query's results are grounded, for both the checker's result type and its provenance analysis, so a search is a source exactly when its type says so.
  - A `grounded` table with no embedding column to search is `E0258`: the word would promise something no operation gives. (Retired 2026-12-04 by [grounded table reads](grounded-table-reads.md) GR-2: every read of a grounded table is grounded now, so the word means something without an embedding column.)
  - Found while building: a prompt citing a grounded record checked the answer against the record's debug or JSON text, which no real answer quotes. A grounded value's citable texts are now the strings it holds, each checked on its own, for a single value and a collection alike.
  - Following a citation to its row must check the reader's access to that row (frontend's answer). No route follows a citation yet; when one does, it reads the row through the table's own permission-checked read.
- **E4c-2. Mark the old tools retired.** Calling `rag_ingest`, `rag_search` or `rag_search_keywords`, or setting `[rag]`, gives a warning naming the typed-table pattern and the migration note. The invention entry moves to typed tables.
- **E4c-3. Remove them** one release after E4c-2, with the migration note in the release notes.

Alternatives considered:
- **Remove the tools now.** Loses per-result provenance, which the invention promises.
- **Keep both for good.** Two ways to retrieve, one of which keeps the model in a config file where no check can see it.
- **Make every table search grounded.** A table of a program's own records is not retrieved knowledge; grounding is consequential, so it is declared.

## E5: embeddings from a local model

Every embedding so far comes from a provider: a key, a bill, a network call, and text leaving the machine. A sentence-transformers model runs in-process instead, offline and free, and pairs with the local reranker (AI breadth B4): embed, search and rerank with no provider at all.

```corvid
import model "models/all-MiniLM-L6-v2" hash:sha256:"…" as minilm effects: local_inference

table Passage:
    key id: String
    text: String
    meaning: Embedding<minilm>

agent remember(id: String, text: String) -> Result<Passage, Conflict<Passage>>:
    return Passage.insert(Passage(id, text, minilm.embed(text)))

agent closest(question: String) -> List<Ranked<Passage>>:
    return Passage.nearest(fn (p) -> p.meaning, minilm.embed(question)).take(5)
```

- **The import is a sentence-transformers folder**, as published: `modules.json` (naming a pooling module), `config.json`, `tokenizer.json`, the ONNX model (`model.onnx` or `onnx/model.onnx`) and `1_Pooling/config.json`. Its hash pin covers those files, as for the other folders.
- **The dimension is read from the folder** (`word_embedding_dimension`), so the source does not repeat it: `Embedding<minilm>` is that long, and every vector the model gives is checked against it.
- **Pooling is the folder's,** as the model was trained: mean of the token vectors under the attention mask, or the first token's, then normalized when `modules.json` has a `Normalize` module. Any other pooling is refused by name when the program is checked, never approximated.
- **A text longer than the model reads is refused,** naming its length and the model's, and pointing to `text.chunks(size)`. An embedding of half a text would silently mean something else.
- **Its identity is the folder's:** the same files give the same identity on every machine, so vectors stored by one machine are searchable on another, and a changed folder's vectors are refused as another model's. The identity is computed by one function the runtime's registry and the PostgreSQL column comment both call.
- **Everything after `embed` is shared** with hosted embeddings: `Embedding<m>` columns, `nearest`, `searched approximately`, trace and replay (a replay serves the recorded vector without running the model), and `@budget` charging the import's effects.

Alternatives considered:
- **Declare the dimension in source** (`import model ... embeds: 384`). Redundant: the folder says it, and a wrong declaration would only be an error to report.
- **Truncate long texts,** as sentence-transformers does by default. Silent loss of meaning; refused instead, with the fix named.
- **A `model` block with `provider: local`.** Two ways to name a local model; `import model` is already how a program brings in a model file.

Steps:
- E5a. The folder, pooling, normalization and length check in `corvid-models`, with a tiny sentence encoder written in code for tests.
- E5b. `Embedding<import>` and `import.embed(text)` in the checker and IR; the local embedder in the runtime's embedding registry; the shared identity function; tables, `nearest`, trace and replay end to end.

## Not in scope

- Hybrid search (keywords and meaning together) and rerankers: AI breadth, which builds on E2 and E3.
- A hosted vector database: AI breadth.
- Converting embeddings between models: there is no meaningful conversion.
