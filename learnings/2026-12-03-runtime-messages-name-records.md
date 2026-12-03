# 2026-12-03: run-time and build messages name your records

A message from `corvid run`, `corvid build` or a WebAssembly build that mentions a record or variant type now uses its declared name, as `corvid check` already did: `Grounded<Note>`, `List<Note>`, `corvid ask [Note]`, where it used to say `struct`.
