# Embedding columns and `nearest` in a built program

Status: built 2026-12-24, all three slices. Slice 3: the tests run on PostgreSQL with pgvector in CI, and give the same answers there as on SQLite. Backend and AI roadmap, "A query's grouped stages and `nearest` are refused in native code", the part still open: `nearest`.

## What a developer gets

The same program runs on the interpreter and as a built binary:

```corvid
model text_small:
    provider: openai
    name: "text-embedding-3-small"
    embeds: 3
    effects: embedding_call

table Note:
    id: Int key
    body: String
    meaning: Embedding<text_small>

agent remember(id: Int, body: String) -> Note uses embedding_call:
    return Note.insert(Note(id, body, text_small.embed(body)))

agent closest(question: String) -> List<Ranked<Note>> uses embedding_call:
    return Note.nearest(n -> n.meaning, text_small.embed(question)).take(3)
```

Today `corvid build` refuses this program. The message says the table "holds an `Embedding`, which native code does not store yet". So a retrieval application can be served by `corvid serve` but not built. After this work it builds, and it answers the same rows in the same order with the same scores.

## Where things stand

- A built program already embeds text. `corvid_embed` calls `Runtime::embed`, the interpreter's path, and the vector comes back as a native tensor object. Models are registered in the runtime as they are for the interpreter, so `Runtime::embedding_identity(model)` answers in a built program too.
- A built program reads and writes rows through the runtime (`ffi_bridge/table_exports.rs`). A row crosses as the record's public JSON. The runtime turns that JSON into column values with `tables::column_from_json` and back with `json_from_column`.
- An embedding has no public JSON form, on purpose. A vector without its model's identity could be compared with another model's vectors, which is exactly what `Embedding<m>` exists to prevent. So both conversions refuse an embedding column, and `corvid_ir::table_not_native` refuses the table before a build starts.
- The interpreter stores an embedding itself (`corvid-vm/src/interp/tables.rs`, `to_column` and `from_column`). It ranks a `nearest` query itself too (`eval_nearest`): it reads the rows the database ranked, takes each stored vector, scores it with `tables::rank_nearest`, and wraps each row in a `Ranked`.

## The design

### 1. A vector crosses the table bridge with its column's model, never as public JSON

The table bridge is not a public surface: the program and the runtime are one process, and the runtime knows each column's declared model. So an embedding field crosses the bridge in the tensor form native code already writes and reads (`{"element", "shape", "data"}`, `TensorValue::to_json`). The runtime stamps that vector with the identity of the column's model on the way in and checks it on the way out. The vector is never JSON outside the process.

- `DeclaredTable` gains `embedding_models: Vec<Option<String>>` in column order. It names the declared model of each embedding column, as `DeclaredTable::from_ir` reads it from the record, so both engines' tables carry it from one place.
- `column_from_json` and `json_from_column` gain the column's model. For an embedding column they convert between the tensor form and the stored bytes through `embedding_column::encode` and `decode`, with the identity from `Runtime::embedding_identity`. A vector of another length, a non-`Float32` vector, or stored bytes of another model fail with the same sentences the interpreter gives today, because they come from the same functions. The JSON shape that crosses is the native tensor's own form, so no new format is invented.
- Public JSON stays as it is. A route, an action or a tool still cannot take or answer an `Embedding`. The typed-JSON encoder and decoder accept `Type::Embedding` only when the caller is the table bridge, which says so through the existing builder hooks (`tensor`), not through a flag a public caller could set.

### 2. One `nearest`, called by both engines

The ranking core moves from `corvid-vm` into the runtime: `Runtime::answer_nearest(target, filter, column, vector, identity, take) -> Vec<(Row, f64)>`. It holds what `eval_nearest` does today, minus turning a row into a value:

- the negative `take` refusal,
- the query with its `NearestOrder`,
- reading each stored vector from its column value,
- skipping a row whose optional embedding is absent,
- `rank_nearest`.

The interpreter turns each `(Row, score)` into its `Ranked` value as it does now. The native bridge turns each into `{"item": <row JSON>, "score": n}`, the public form of `Ranked` that `corvid_public_json::ranked_decl` already defines, and the typed-JSON decoder builds the native record. Native code holds a `Ranked<Row>` as a record per row type (`ranked_record`, ids from `corvid_types::RANKED_RECORD_IDS`), as it holds a `Conflict<Row>`. So the two engines cannot rank differently: there is one ranking.

`grounded` tables stay refused natively for now (`table_not_native` names them), so a grounded `nearest` is not part of this work.

### 3. The checks

`table_not_native` stops refusing an embedding column. `native_ability` stops refusing the `nearest` stage. Every other refusal stays where it is.

## Alternatives considered

- **Give `Embedding` a public JSON form.** Rejected. It would let a vector leave the program without its model, and the embedding-types proposal deliberately has no public form. Only the internal bridge needs to carry one.
- **Store embeddings in native code itself**, writing the `CVE1` bytes in generated code. Rejected under single source of truth: the byte format, the identity check and pgvector's text form would each get a second copy, in Cranelift.
- **Keep `nearest` in each engine.** Rejected for the same reason. The interpreter's ranking would need a native twin, and the two would drift on ties, absent vectors or the `take` refusal.

## The three tiers

- **Backend:** a retrieval table and its search build into a server binary, with the same rows and scores as `corvid serve`.
- **Interface:** nothing changes. A page shows a `Ranked` row's fields as before, and an embedding is still never sent to a page.
- **AI:** an assistant's tool that searches a table (for example `closest` above) runs in a built server too. Its effects, budget and trace are unchanged, because the embed call and the query are the runtime's own.

## Stability

No program's answer changes. A program that was refused by `corvid build` now builds. Public JSON is unchanged, so no route, SDK or trace format moves. The stored bytes are the ones the interpreter writes, so a database written by `corvid serve` is read by the built binary and the other way round. That is tested.

## Slices

1. **Store and read an embedding column in a built program:** `insert`, `get` and a plain query. It is held by a test that runs the same program on the interpreter and built, each on its own SQLite database filled the same way, and also reads a database written by the other engine.
2. **`nearest` in a built program**, through `Runtime::answer_nearest`, which the interpreter calls too. It is held by the same kind of test: same order, same scores, with `where` and `take`, and with an absent optional vector.
3. **PostgreSQL** (pgvector) runs in CI on both engines.

Out of scope: `grounded` tables in native code, which is its own item, and a live view of a `nearest` search, which is still refused on both engines.

## Who touches what

`corvid-vm/src/interp/tables.rs` is the interpreter's area, and `corvid-runtime/src/tables` is shared. Slice 2 changes `eval_nearest` to call the runtime. The other session is told before either file changes.
