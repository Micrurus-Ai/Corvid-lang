# `std.secrets` — Executing secret access with a replay-safe trace contract

> **Status:** executing. Two tools read environment-backed secrets
> through `secrets::SecretRuntime`; one RuntimeChecked guarantee
> (`secrets.trace_never_carries_value`) governs what reaches traces.

## Quick reference

```corvid
import "std:secrets" use secret

tool call_service(key: Secret) -> Bool

agent main() -> Result<Bool, String>:
    key = secret("EXAMPLE_SERVICE_KEY")?
    return Ok(call_service(key))
```

### `secret(name: String) -> Result<Secret, String> uses secrets_read`

Reads the environment variable `name` as a `Secret`: text the program
can compare with `==` (in constant time) and pass to the tools that
need it, and that the compiler keeps out of every place its text could
leave the program. An empty name, an unreadable variable and a missing
variable are `Err`, because there is no secret to return. A tool that
takes a `Secret` receives the text, and every record of the call holds
`<redacted>` in that position. [Cryptography: secrets](../cryptography.md#secrets)
has the rules.

### `secret_read(name: String) -> Result<SecretReadEnvelope, String> uses secrets_read`

Reads the environment variable `name` and returns its text as a plain
`String` in the envelope. Prefer `secret(name)`: a `String` can reach a
log, a prompt or another tool's trace, which a `Secret` cannot. A MISSING secret is `Ok` with
`present: false` — absence is a modeled state, not an error. Err is
reserved for recoverable failures (empty name, unreadable variable).

### Constructing example values

`secret_present(name: String, value: String)` and `secret_missing(name: String)` both return a `SecretReadEnvelope` without reading the environment. The first keeps the supplied value and sets `present` to true. The second sets `present` to false and uses an empty string for `value`. Use `present` to distinguish a missing value from a present empty string.

## The trace contract (the invention)

Three properties hold together, and each is test-pinned:

1. **The program receives the real value** — `envelope.value` is the
   live secret, because programs need it to work.
2. **The trace never does** — the recorded ToolResult carries a
   redacted copy. For `secret_read`, `value` is replaced by the
   `<redacted:XY>` marker (final two characters — enough to
   correlate, never enough to recover) and `value_redacted: true`.
   For `secret`, the result is `<redacted>` with no characters kept.
3. **Replay re-reads the live environment** — Substitute-mode replay
   re-executes the env read instead of substituting (there is
   nothing usable in the trace to substitute). The same
   read-passthrough rule `db_query` follows: env reads are
   process-internal inputs and cannot escape. If the environment
   differs at replay time, the run diverges HONESTLY instead of
   replaying a value the trace never stored. Replay steps past the
   recorded read, so the calls after it stay aligned with the trace.

## Forwarding a secret to another tool

A secret read with `secret` and passed into another tool's arguments
is recorded as `<redacted>` in that tool's trace events, and replay
matches the redacted argument against whatever secret it re-reads.
The text of a secret read with `secret_read` is an ordinary `String`
the program can put anywhere. The runtime still knows it read a secret,
so a trace replaces that text wherever it appears (see below); prefer
`secret`, which the compiler also keeps out of logs and prompts.

## What a trace, a record and an error replace

A secret is replaced with `<redacted>` because of what it is, not because
of what its environment variable is called. Wherever its text appears in
a trace event, a stopped job's record or a failure's message, the runtime
replaces:

1. **Every secret the program or its configuration read as one**, from
   the moment it is read: `secret(name)` and `secret_read(name)`, a
   connector's or a collector's `auth`, a column's key, a model
   provider's key, a sign-in provider's client secret. The variable can
   have any name.
2. **The password inside an address**, found by the address's shape:
   `postgres://app:<redacted>@db.internal/orders`. The host, the port and
   the path stay, because they say which server was called. This holds
   for any address in the text, and for every address-shaped value in
   the environment. A password that is also written elsewhere in its
   own address (`postgres://postgres:postgres@localhost/app`) is replaced
   inside the address only, not as a word wherever it appears.
3. **As a net under those two**, the value of an environment variable
   whose name is, or ends in, `KEY`, `TOKEN`, `SECRET` or `PASSWORD`
   (`OPENAI_API_KEY`, `DB_PASSWORD`), and the value of a query parameter
   with such a name in an address in the environment (`?api_key=...`).
   This is a guess from a name. It is kept so a secret the program holds
   and has not read yet is still hidden.

A value shorter than six characters is not replaced: it protects nothing,
and replacing every `1` would make a trace unreadable.

An error that comes from the HTTP library or the Postgres driver shows
each address with its host and path, and without its user name, password
or query: `error sending request for url (https://api.example/v1/items)`.

**What the runtime cannot know.** A secret written as a literal in
source, and a key in a query parameter under another name in an address
the program builds itself (`"https://api.example/v1?auth=" + ...`), are
ordinary text to the runtime. Read the value with `secret(name)` and it
is known from then on.

## Related references

- [`core-semantics.md`](../core-semantics.md) — the
  `secrets.trace_never_carries_value` guarantee row.
- `corvid tour --topic secrets` and `corvid tour --topic replay-safe-secrets` — runnable demos.
- [`cryptography.md`](../cryptography.md#secrets) — the `Secret` type.
- `crates/corvid-runtime/src/secrets.rs` — `SecretRuntime` + the
  guarantee anchor.
- `std/secrets.cor` — the tool declaration + envelope.
