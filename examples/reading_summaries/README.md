# Reading list with summaries

Add a book and a model says in one sentence what it is about and whether it is worth reading in full. The page lists the books, searches them by title or author, counts what is still to read, and marks a book finished.

```sh
corvid migrate plan
corvid migrate up
corvid serve
```

Open `http://127.0.0.1:8080/`. It runs with no API key: `answers/summarize.jsonl` holds the answer for one book ("Dune" by Frank Herbert). Any other book is stored as "not summarised yet", because the call to the model has a fallback. Set a provider's key and `CORVID_ANSWERS=live` to have a model summarise every book.

It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md), which records what building it found.
