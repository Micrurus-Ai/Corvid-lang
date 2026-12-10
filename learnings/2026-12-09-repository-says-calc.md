# 2026-12-09: the docs, examples and standard library use `calc` and the new lambdas

Everything you read or copy from now uses the new spellings: the book, the reference, the guides, the examples, `corvid new` projects, the tour and the standard library.

```corvid
calc is_urgent(priority: Int) -> Bool:
    return priority >= 8

agent main() -> Int:
    return [3, 9, 8].filter(p -> is_urgent(p)).length()
```

If you find `fn` in a current doc page, it is one of two things: the note in the grammar reference about the old spelling, or a signature under `import python`, which keeps its `fn` for now.

Your own project is converted by running `corvid fmt` once.
