# A reserved word used as a name is one error that offers another name

The language keeps some words for itself (`tool`, `agent`, `type`, `propose` and the rest), and a field, a parameter or a local cannot be named one of them. `corvid check` now says so in those words, at each place the word is written as a name, and offers a name made from yours:

```
[E0056] error: `tool` is a word the language keeps for itself, so it cannot be a name here
 7 │     tool: String where not_blank
   │ Help: use another name, such as `tool_name`: write `tool_name` here and wherever this name is used
```

Nothing else is reported for that mistake: the rest of the table, action or agent is read as written, so its other fields and parameters are known, and a mistake of its own elsewhere in the file is still shown beside it. A declaration that holds a syntax error gives no "never uses its parameter" warning either.

The reserved words are listed in the book's [syntax basics](../docs/book/04-syntax.md) and in the [grammar reference](../docs/reference/grammar.md).
