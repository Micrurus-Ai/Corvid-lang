# 2026-12-03: `text.chunks(size)` runs in native code

**What shipped (launch track item 12, embedding types, E4b widening).**
- **Before:** native code refused `TextChunk` by name, so any program that cut text into chunks for an embedding table ran on the interpreter.
- **Runtime:** a native program now calls `corvid_string_chunks`. It cuts the text with the chunker the interpreter and `rag_ingest` use, and builds the `List<TextChunk>` from the decode plan of the result type, as `find_regex` builds its matches.
- **Codegen:** `TextChunk` is rewritten as an ordinary record before ownership analysis (`text_chunk_record.rs`, the `RegexMatch` pattern). Field reads, reference counting, list slots and `to_json` then work unchanged.
- **One refusal for both tiers:** `rag::text_chunks(text, size)` is the single place that refuses a size below 1. Both tiers call it, so they word the refusal the same: "`chunks` needs a chunk size of at least 1 character, got 0". The interpreter used to wrap its own text in a type-mismatch message, which read as "expected `a chunk size of at least 1 character for `chunks``, got `0`".
- **Tests:**
  - `chunks_are_cut_alike_on_both_tiers` checks the same pieces and offsets as the runtime chunker, the same JSON, and that an empty text gives no chunks, with no leaks;
  - `a_chunk_size_below_one_stops_the_binary_by_name`;
  - the driver's `text_chunks.rs` now asserts a chunk is a native record.
- **Docs:** the RAG stdlib reference, the invention catalog and the proof matrix.

**Kept as it was:** an entry agent cannot return a `TextChunk` itself on the command line, the same rule as `RegexMatch`. It returns the chunk's `text` or `to_json()` instead.

**Three tiers.**
- **Backend:** one chunker on both tiers, so a compiled ingestion job fills an embedding table with exactly the rows the interpreter would.
- **Frontend:** the contract's `TextChunk` is unchanged.
- **AI:** retrieval pipelines can now be compiled, which is where large ingestion runs need the speed.
