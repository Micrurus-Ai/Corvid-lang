# 2026-12-10: "no model is named" says how to run from recorded answers

A program stopped for having no model is now also told how to run with none:

```text
... To run with no model at all, answer from the recorded answers in `answers/`: set CORVID_ANSWERS=recorded, or `answers = "recorded"` under `[models]` in corvid.toml.
```

`corvid test` answers prompts from `answers/` by itself. `corvid run` and `corvid serve` do so only when told, by that variable or that line. A project made by `corvid new` has the line; a program in one file does not.
