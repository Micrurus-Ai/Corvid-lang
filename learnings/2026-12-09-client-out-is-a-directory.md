# 2026-12-09: `--out` for a generated client is a directory

```
corvid contract ts-client main.cor --out client
```

writes `client/types.ts` and `client/api.ts`.

`--out client.ts` used to create a folder named `client.ts`. It is now refused with the reason and what to pass instead, and nothing is written.
