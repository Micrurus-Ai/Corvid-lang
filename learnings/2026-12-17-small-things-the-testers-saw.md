# A misspelt field in a record you build names the one you meant

2026-12-17

Building a record with a field name it does not have now suggests the nearest one, as reading a field already did:

```corvid
type Book:
    title: String
    author: String

agent main() -> String:
    b = Book { titel: "Dune", author: "Herbert" }
    return b.title
```

```
`Book` has no field named `titel`; did you mean `title`?
```

A name close to no field (`publisher`) gets no guess.
