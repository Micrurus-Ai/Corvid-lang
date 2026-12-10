# 2026-12-09: `corvid fmt` writes `Incident { a: 1 }`

The formatter now writes a record's braces the way the book does, with a space inside:

```corvid
row = Incident { title: "a", level: 1 }
next = Incident { level: 2, ..row }
```

The same goes for patterns (`Incident { level: 2, title } -> title`, `Incident { .. } -> ...`). A map keeps closed braces (`{"a": 1}`), and so do empty braces (`{}`).

Running `corvid fmt` on a project formatted before this change will respace its record literals once.
