# 2026-12-28: a body that is not JSON is told so in one plain sentence

A request whose body is not JSON is answered `400` with `"error": "invalid_json"`, as before. Its `detail` is now a sentence for a person, the same on `corvid serve` and on a built server:

```text
{"detail":"The body is not JSON: it stops being JSON at line 1, column 2.","error":"invalid_json"}
{"detail":"The body is not JSON: it ends early, at line 1, column 14.","error":"invalid_json"}
{"detail":"The body is not JSON: nothing was sent.","error":"invalid_json"}
```

It was the JSON reader's own words: "key must be a string at line 1 column 2", "EOF while parsing a value at line 1 column 14".

`corvid act --json` says the same on one line: ``error: `--json` is not JSON: it ends early, at line 1, column 13``.
