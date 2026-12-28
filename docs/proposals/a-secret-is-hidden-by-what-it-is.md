# A secret is hidden by what it is

**Status:** built with this proposal (readiness item 635).
**Owner:** backend. It changes no grammar.

## The problem

A trace, a stopped job's record and a failure's message replace a secret with `<redacted>`. Until now the runtime decided what a secret was from one thing: the name of its environment variable. A value was replaced when the name ended in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD`, and not otherwise.

That is a guess, and it misses two ordinary cases:

- **A credential under another name.** `secret("PAYMENTS_CREDENTIAL")` reads a secret, the program says so in source, and the trace still wrote its text when it turned up inside another value.
- **A password inside an address.** `ORDERS_DATABASE=postgres://app:password@db/orders` holds a password, and no name says so.

Separately, the HTTP and database libraries write the address they were given into their errors. Model, embedding and MCP calls already stripped it; `std:http`, sign-in, signing-key fetches, trace export, the connectors and two commands printed the library's error as the library wrote it.

## The decision

### 1. A secret is what the runtime read as one

The runtime knows a value is a secret at the moment it reads it as one. It notes the value then (`known_secrets::note`), and every trace, record and message replaces it from that moment, including a trace that was already open.

| Read as a secret | Where |
| --- | --- |
| `secret(name)` and `secret_read(name)` in a program | `SecretRuntime::read_env` |
| A connector's or a collector's declared `auth`, a column's key | the same function |
| A model provider's key | `ModelProvider::key_from_env` |
| A sign-in provider's client secret | where `identity` reads its configuration |
| The password in an address the runtime connects to: a table's database, a collector, a model server | where each address is read |

This is the rule. It needs no naming convention, and it cannot be wrong about what a value is, because the program or its configuration said so.

### 2. The password of an address is found by its shape

In `scheme://user:password@host/path?query`, the password is the part between the first `:` after `//` and the last `@` before the first `/`. That is how every library reads it, so the runtime can find it with no list of names.

- **In a record** (a trace event, a stopped job's record, a failure's message shown to a fallback), the password of any address is replaced and everything else stays: `postgres://app:<redacted>@db/orders?sslmode=require`. This holds for an address the runtime has never seen.
- **In the environment**, the password of every address-shaped value is noted when a trace opens, so it is also replaced where it appears on its own, outside the address. One exception: a password that is also written elsewhere in its own address, as in `postgres://postgres:postgres@localhost/app`, is not noted on its own. It is public in the address itself, and replacing the word everywhere would replace `postgres` in every message. Inside an address it is still replaced, by its position.

### 3. One function makes the text of a library's error

`corvid_text::library_error::message` is the one way an error from the HTTP or database libraries becomes text. Every address in it is shown with its scheme, host, port and path, and without its user name, password, query or fragment. The runtime's `library_error::message` calls it and then replaces every secret the process knows.

It works on the error's text, not on a library's type, for two reasons. An address can sit in an error's cause, where a typed accessor does not reach. And the connectors' crate sits below the runtime, so a function that named `reqwest` in the runtime could not serve it; `corvid-text` depends on no library and both can call it.

A test over the source (`every_library_error_is_made_by_one_constructor.rs`) fails when a file sends a request and turns its error into text any other way.

### 4. What stays shown

The host, the port and the path. A person debugging "cannot connect" needs to know which server, and none of the three is a credential. The whole query goes from a library's error, because a provider's key can ride there (Gemini's `?key=`) and no rule can tell `page=2` from `key=...` for certain.

## What is still guessed from a name

Two things, and both sit under the rules above as a net, not as the rule:

- **A variable named like a secret.** A value whose variable's name is, or ends in, `KEY`, `TOKEN`, `SECRET` or `PASSWORD` is still replaced. It covers a secret the program holds and has not read yet. Removing it would un-hide values that are hidden today.
- **A query parameter named like a secret, in an address in the environment.** `SERVICE_URL=https://api.example/v1?api_key=...` has its `api_key` value noted, by the same four names.

"No hidden defaults" asks that a consequential policy is not chosen by silence. Guessing in the hiding direction does not choose a weaker posture for anyone: the worst a wrong guess does is replace a value that was not a secret. A list of names would be the wrong tool as the rule, because a name it lacks leaves a secret in a trace; that is why the rule is what the runtime read, and the names are only a net.

What is not covered, and is said on the reference page: a secret written as a literal in source, and a query parameter under another name in an address the program builds itself. Neither is known to the runtime. `secret(name)` is the way to make one known.

## Alternatives considered

- **A longer list of names** (`_CREDENTIAL`, `_URL`, `_DSN`). Still a guess, and `_URL` would replace whole addresses, losing the host a person needs.
- **A `secrets:` list in `corvid.toml`.** A second place to say what `secret(name)` already says in source. If a program needs a value hidden that it never reads as a secret, this can be added; it is not needed to close this item.
- **A typed constructor per library** (`reqwest::Error`, `tokio_postgres::Error`). It cannot serve the connectors' crate, and misses an address in an error's cause.
- **Strip the query from addresses in records too.** A trace's recorded request is what replay compares, and a query is usually data (`?page=2`). Only what is certainly a credential is replaced there.

## All three tiers

- **Backend:** the declaration `secret(name)` is what makes the value known; nothing is repeated in configuration.
- **Interface:** a served failure's answer never carried a library's error (the answer is a fixed sentence; the detail goes to the server log), and that stays.
- **AI:** a model's or an assistant's tool call is recorded through the same trace, so a secret a tool was handed is replaced the same way. Nothing new is exposed.

## Both engines

Traces, records and the runtime's errors are made by `corvid-runtime`, which the interpreter and a built program both link. The rules live there and in `corvid-text`, so both engines apply them. The server `corvid build` generates writes some lines of its own; those are listed in the dev-log entry for the native session.

## Stability

Traces written before are read as before: replay applies today's rules to each recorded event, so an old trace holding a password compares equal to a live call. A message's wording changes where it named an address: the address now shows without its password and query. The release record is `docs/releases/next-a-secret-is-hidden-by-what-it-is.md`.

## Out of scope

- A Postgres connection string in key-value form (`host=... password=...`). The driver does not echo it, and a test holds that the connect error names no password.
- Replacing known secrets in everything a program prints itself (`print`), which is the program's own output.
