# 2026-12-03: `text.chunks(size)` works in compiled programs

A program that cuts text into chunks, for example to fill an embedding table, now compiles to a native binary instead of running on the interpreter:

```text
for piece in document.chunks(800):
    Chunk.insert(Chunk(source + "#" + piece.start.to_string(), piece.text, piece.start, text_small.embed(piece.text)))
```

- A compiled program gets exactly the chunks the interpreter gives: the same text, `start` and `end`.
- A size below 1 stops the program on either tier with: `` `chunks` needs a chunk size of at least 1 character, got 0 ``.
