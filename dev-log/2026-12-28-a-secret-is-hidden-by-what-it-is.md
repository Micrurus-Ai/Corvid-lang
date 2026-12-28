# A secret is hidden by what it is, not by its variable's name

Readiness item 635, found by reading the code and not reproduced when it was filed. The proposal is [a secret is hidden by what it is](../docs/proposals/a-secret-is-hidden-by-what-it-is.md).

## What was wrong, reproduced

Each of these was written as a test against the unfixed code first (`crates/corvid-runtime/tests/a_secret_is_hidden_by_what_it_is.rs`), with fake values, and failed:

- **A trace** held the password of a database address kept in a variable whose name did not end in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD`.
- **A trace** held the password of an address it was handed in a tool's arguments.
- **A trace** held a secret the program had read with `SecretRuntime::read_env` (what `secret(name)` calls) under the name `..._PAYMENTS_CREDENTIAL`. The same text came through `Tracer::redact_text`, which a fallback's `failure.message` reads, and through a stopped job's record.
- **A stopped job's record** held the password of an address the program printed.
- **`std:http`**: a request to a closed port printed the key in its address's query. The library hid the password itself.
- **Sign-in**: the call that asks a provider who the person is printed the key in its address's query.

Two did not reproduce. A failed Postgres connection for a table never printed its address: the driver does not echo it, and `connection_config` already avoided quoting it. A failed signing-key fetch did not print its address in the error's `Display` form; its `Debug` form is now checked too.

## What was decided

**What makes a value a secret is that the runtime read it as one.** `known_secrets::note` is called where a secret is read (`SecretRuntime::read_env`, a provider's key, a sign-in client secret, a basic credential as it is encoded) and where an address is taken in (`known_secrets::note_address`: a table's database, a model server, an MCP server, a collector). A `RedactionSet` built from the process follows that set, so a secret read after a trace opened is replaced from then on. The choice was between this and a longer list of names; a list is a guess that leaves the secret in a trace whenever a name is missing.

**The password of an address is found by its shape**, with no list: `scheme://user:password@host`. A set built from the process replaces it in any text, seen before or not. A set made by hand (`RedactionSet::empty()`) does not, so a test that wants no redaction still gets none.

**One function makes a library's error into text.** It lives in `corvid-text` (`library_error::message`) and works on the error's text, because the connectors' crate sits below the runtime and could not call a function there, and because an address can sit in an error's cause where a typed accessor does not look. The runtime's `library_error::message` calls it and then replaces the known secrets.

**The suffix rule stays, as a net.** It is the only guess from a name: a variable, or a query parameter in an address in the environment, named `KEY`, `TOKEN`, `SECRET` or `PASSWORD` or ending in one after `_` or `-`.

**The host and the path stay shown; the query goes from a library's error.** A collector's export error keeps showing no address at all, as before: its address is configuration, and a credential in its path cannot be found by shape.

## Found and made stronger on the way

- `RedactionSet` derived `Debug`, which printed every secret it held. It now prints how many.
- `RedactionSet::from_env` read the environment with `std::env::vars()`, which panics on a variable that is not Unicode. It now skips such a variable.
- `OtelExportError::Http` held the library's error, so its `Debug` form printed the collector's address. It now holds the text made by the constructor.
- `corvid serve` wrote a failed request's full cause to its log as it was. That one line now replaces known secrets and address passwords.
- `corvid act --remote` printed the server's address as typed; it is shown without credentials.

## For the native session

Nothing was changed under `crates/corvid-runtime/src/ffi_bridge` or `crates/corvid-driver/src/build`; neither uses the HTTP library or the Postgres driver directly. The server `corvid build` generates (`server_render.rs`) writes these to its log without replacing anything:

- the handler's or a child's standard error, relayed whole (the `String::from_utf8_lossy(&out.stderr)` lines, and `said`);
- `corvid: {error}` at start-up, `corvid server: not ready: {why}`, and `an answer could not be kept for retries: {error}`.

The text in them comes from the runtime, so a library's error in it is already made by the constructor. What they lack is the last pass `corvid serve` now makes on its failure line (`redact::of_the_process().redact_within`).

## Proof

See the pull request for the result lines of each run. The source scan (`every_library_error_is_made_by_one_constructor.rs`) reads every crate's `src` and fails on a call that turns an HTTP or Postgres error into text any other way; its own test feeds it each shape it must catch.
