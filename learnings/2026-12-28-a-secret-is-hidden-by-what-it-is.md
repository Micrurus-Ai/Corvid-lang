# A secret is hidden by what it is

A trace, a stopped job's record and a failure's message now replace a secret because the program read it as one, not because its environment variable has a particular name. `secret("PAYMENTS_CREDENTIAL")` is hidden as `secret("PAYMENTS_API_KEY")` always was, from the moment it is read.

The password inside an address is hidden too, by the address's shape: a trace holds `postgres://app:<redacted>@db.internal/orders`, with the host and the database still there to read.

An error from the HTTP library or the Postgres driver shows the address it failed on without its user name, password or query, in every call: `std:http`, sign-in, trace export, connectors, model calls, `corvid act --remote` and `corvid migrate`.

A variable named like a secret (`..._KEY`, `..._TOKEN`, `..._SECRET`, `..._PASSWORD`) is still hidden, as a net. What the runtime cannot know is a secret written as a literal in source; read it with `secret(name)`.

Reference: [what a trace, a record and an error replace](../docs/reference/stdlib/secrets.md#what-a-trace-a-record-and-an-error-replace).
