# A secret is hidden by what it is, and an error shows an address without its password

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

**What a trace, a stopped job's record and a failure's message replace.** Before, a value was replaced with `<redacted>` only when its environment variable's name ended in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD`. Now a value is replaced because of what it is:

- Every secret the program or its configuration read as one, whatever its variable is called: `secret(name)` and `secret_read(name)`, a connector's or a collector's `auth`, a column's key, a model provider's key, a sign-in provider's client secret. It is replaced from the moment it is read, in a trace that was already open too.
- The password inside any address: `postgres://app:<redacted>@db.internal/orders`. The host, the port and the path stay.
- The password, and a query parameter named like a secret, inside every address-shaped value in the environment, wherever that text appears.
- As before, the value of a variable named like a secret. The name may now also be exactly `KEY`, `TOKEN`, `SECRET` or `PASSWORD`, or end in one after a `-`.

**What an error from the HTTP library or the Postgres driver says.** Every such error now shows each address with its scheme, host, port and path, and without its user name, password, query or fragment.

| Before | Now |
| --- | --- |
| `error sending request for url (https://someone:password@api.example/v1/items?api_key=...)` | `error sending request for url (https://api.example/v1/items)` |

This already held for model, embedding, speech, image, transcription and MCP calls. It now holds for `std:http`, sign-in (the token, user and signing-key calls and OIDC discovery), trace export to a collector, the `corvid connectors` commands, `corvid act --remote` and `corvid migrate`.

## Why

A database address with a password in it, or a credential kept under a name like `PAYMENTS_CREDENTIAL`, was written to a trace as it was, and a request that could not be sent printed the whole address it was sent to. A trace or a log its author believed was safe to share held a credential.

## Who is affected

- **A program that reads a secret with `secret_read(name)` and passes its text on.** The text is an ordinary `String`, and a trace used to record it where the program put it. A trace now holds `<redacted>` there. A replay of such a trace serves the recorded form and prints the warning it already prints for a replaced secret.
- **Anything that reads the text of a failed request's error** and expects the query or the user name of the address in it. They are no longer there. The host and the path are.
- **A trace that records an address with a password**, in a tool's arguments or result. The password is `<redacted>` in the trace; the program still receives the real text.

## What stays the same

- Traces written by earlier releases are read and replayed as before. Replay applies today's rules to each recorded event, so an old trace that holds a password still matches the live call.
- The trace's format and every event's fields.
- A value shorter than six characters is not replaced.
- Both engines: the interpreter and a built program write traces and make these errors with the same code.

## What is still a guess

A variable, or a query parameter in an address in the environment, named like a secret is replaced on the strength of its name. A secret written as a literal in source, or carried in a query parameter under another name in an address the program builds, is not known to the runtime. Read it with `secret(name)` and it is. See [what a trace, a record and an error replace](../reference/stdlib/secrets.md#what-a-trace-a-record-and-an-error-replace).
