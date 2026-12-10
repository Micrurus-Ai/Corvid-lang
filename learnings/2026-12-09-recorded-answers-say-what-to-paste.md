# 2026-12-09: a missing recorded answer tells you what to paste

When a prompt asks something its `answers/` file has no answer for, the run stops and shows the question and a ready line:

```text
prompt `summarize` has no recorded answer for what it asked. It asked:
    Summarize these notes: "Buy bread."
To answer it offline, add this line to `/home/you/app/answers/summarize.jsonl` with the answer you want:
    {"asked":"Summarize these notes: \"Buy bread.\"","answer":""}
Or record a model's answer once with `corvid run --live --record`.
```

Paste the line, write the answer you want in it, and run again. When the prompt returns a record or a sum type, the line already has that shape: empty text, zeros, empty lists and the first variant.

The file format, and how every type is written in it, is in the [recorded answers reference](../docs/reference/recorded-answers.md).
