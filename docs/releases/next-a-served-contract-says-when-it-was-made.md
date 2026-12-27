# A served contract says when it was made

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What was fixed

The Application Contract's `generated_at` read `"unknown"` wherever it was published: at `/.well-known/corvid` under `corvid serve`, and in the files `corvid contract app` and `corvid contract corvid-ai` write. It now says when the contract was made from the program's source, as an RFC 3339 UTC time to the second, such as `"2026-12-26T09:14:03Z"`.

- `corvid serve` makes its contract once, as it starts, so every answer from one server carries the same time.
- When `SOURCE_DATE_EPOCH` is set, the field is that time instead of the clock, as reproducible builds expect. Set it to the commit's time (`git log -1 --format=%ct`) and a contract written by `corvid contract app` is the same bytes on every run, so a copy kept in a repository does not change for nothing.
- A built server (`corvid build --target=server`) serves the same contract, carrying the time it was built, or `SOURCE_DATE_EPOCH` when it is set; `corvid build` refuses a malformed `SOURCE_DATE_EPOCH` by name and builds nothing.
- A `SOURCE_DATE_EPOCH` that is not a whole number of seconds is refused by name: `corvid serve` does not start, and `corvid contract` writes nothing.

The field's name and type are unchanged. A reader that looked for `"unknown"` now finds a time.
