# 2026-12-03: Swapping an embedding model is caught when you plan

`corvid migrate plan` now records which model each embedding column was made for. If you change the model behind `Embedding<text_small>`, even to one with the same length, the plan is refused before anything is written:

```text
refused: table `Passage`: column `meaning` was made for another embedding model than it now declares, and no stored vector converts to another model's; add a new column, embed the text into it, then retire this one
```

Renaming the column with `renamed from` keeps its record.
