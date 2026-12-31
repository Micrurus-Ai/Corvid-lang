# Backend basics

This guide covers the backend server tier. `corvid serve` runs a
program's `server` block and actions from source, and `corvid build
--target=server` builds them into a server of its own that answers
the same routes and actions. The [CLI reference](../reference/cli.md#built-servers)
lists what a built server answers. Not built yet: custom middleware
written in Corvid, and CORS or rate limits declared in source.

## What the rendered backend gives you

- Routes declared in Corvid source as `server` blocks.
- The middleware pipeline: tracing-headers, body-limit
  enforcement (413 on exceed), handler-isolation timeout (504 on
  exceed), graceful shutdown via tokio oneshot.
- Generated `/healthz` + `/readyz` endpoints from runtime state.
- Per-route effect-row enforcement: dangerous routes require the
  caller's auth context to carry the configured permission +
  approve boundary (see [`auth.md`](./auth.md)).

## Declaring a server

The canonical shape, copy-pasted from
`examples/backend/refund_api/src/refund_api.cor`:

```corvid
type RefundRequest:
    order_id: String
    amount: Float
    reason: String

type RefundResponse:
    receipt_id: String
    status: String

type RefundStatus:
    service: String
    mode: String

effect transfer_money:
    cost: $0.05
    trust: human_required
    reversible: false
    data: financial

tool issue_refund(req: RefundRequest) -> String dangerous uses transfer_money

agent approve_refund(req: RefundRequest) -> RefundResponse uses transfer_money:
    approve IssueRefund(req)
    receipt_id = issue_refund(req)
    return RefundResponse(receipt_id, "approved")

agent refund_status() -> RefundStatus:
    return RefundStatus("refund_api", "contract")

identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
    roles:
        finance_reviewer: "approvals.decide"

traces: none

server refund_api:
    timeout: 30s
    route GET "/status" -> json RefundStatus:
        return refund_status()
    @approval(role: "finance_reviewer", risk: "financial_refund", data: "financial", expires_ms: 600000, max_cost_usd: $2500.0, irreversible: true)
    route POST "/refunds" body RefundRequest -> json RefundResponse uses transfer_money requires authenticated:
        return approve_refund(body)
```

Notes on the shape:

- `route GET "/status" -> json RefundStatus: ...` — `GET` is the
  HTTP method, `/status` is the path, `json RefundStatus` is the
  return content-type + return type. The body is an inline
  expression that returns the typed value.
- `route POST "/refunds" body RefundRequest -> json RefundResponse uses transfer_money: ...`
  — `body RefundRequest` parses the request body as the typed
  shape; `uses transfer_money` declares the effect row the route
  carries; the body block can reference the parsed body as
  `body`.
- `route GET "/refunds/{refund: Int}" -> json RefundStatus: ...` — a
  `{...}` part of the path is a parameter, read as `path.refund`.
  `{refund: Int}` makes it an `Int`; `Float`, `Bool`, `Decimal`,
  `Instant`, `Duration`, a time zone, currency, locale, `Bytes`, or a
  type of plain variants (`{status: Status}`, read by the variant's
  name) work the same way. `{refund}` alone is a `String`. A request
  whose segment is not its type is answered with a 400 naming the
  parameter before the handler runs. The contract and the generated
  clients carry the type, and `live` paths read parameters the same way.
- A path matches exactly as declared, on `corvid serve` and on a built
  server alike. A trailing slash is another path: a route declared
  `"/order"` does not answer `/order/`, `/order//` or `//order`, which
  are answered `404`. A parameter takes one segment that is not empty, so
  `/refunds/` and `/refunds/7/` reach no route; its `%XX` escapes are
  decoded once (`a%2Fb` is the value `a/b`), and a segment that is not
  text once decoded reaches no route. Where two declared paths both take
  a request, the one that writes out the first segment where they differ
  wins over the one with a parameter there: `/refunds/latest` is answered
  by its own route, not by `/refunds/{refund}`. The query
  string is not part of the path.
- `query Search` reads the query string into the record `Search`, with
  the same types per field, plus `Option` (left out of the URL when
  absent, `None` in the handler) and `List` (the name repeated:
  `?status=Open&status=Closed`). A value is read exactly as it would be
  in a JSON body, so `?total=19.90` keeps its digits.
- To act as the signed-in person with their provider, declare the
  provider with a block: `provider github:` then
  `keep_token: scopes("repo")` indented under it. Sign-in then asks for
  those scopes and keeps the token, and `by.token("github")` on a
  `Caller` is an `Option<Secret>` you pass to an operation's
  `auth: bearer(token)`. Without `keep_token:` nothing is kept, and the
  checker refuses `by.token` for that provider (E0717). Each read is
  recorded in the trace as present or absent, never the token, and a
  replay takes the same branches without it. Kept tokens are stored, so
  the identity block declares the key they are sealed under, the same
  form a database uses: `encryption: key(secret("IDENTITY_DATA_KEY"))`
  (`corvid keys new` prints one); without it, `keep_token:` is refused
  (E0732). `corvid serve` with a data directory keeps each token sealed
  to its provider and person in `kept_tokens.sqlite`, so it survives a
  restart and another instance sharing the directory reads it; signing
  out of a person's last session deletes their tokens. Add `, refreshed`
  (`keep_token: scopes("repo"), refreshed`) to keep the person connected:
  sign-in then asks for offline access (Google's `access_type=offline`,
  the `offline_access` scope for Microsoft and generic OIDC providers;
  GitHub, Slack, Discord and Apple return a refresh token under the app's
  own settings) and keeps the refresh token, sealed the same way. When
  `by.token(...)` finds the token expired, it is renewed once at the
  provider, for every request waiting on it, and the new pair is kept. A
  provider that refuses the refresh deletes both tokens, so the read is
  `None` and the program offers sign-in again; a provider that cannot be
  reached keeps them for the next read. A replay never contacts the
  provider. The contract marks the provider `kept_token_refreshed`.
  Native builds refuse `by.token`. Run the route with `corvid serve`.
- A provider's webhook is a verified route:
  `route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json Nothing:`.
  `corvid serve` checks the signature over the exact bytes that arrived
  before the body is decoded, and answers 401 (`webhook_signature_invalid`
  or `webhook_expired`) without running the handler. The schemes are
  `stripe`, `standard_webhooks`, `slack`, `github` and `linear`. A scheme
  that signs a time needs `within:` (30 seconds to 1 hour; there is no
  default window), and `github` and `linear`, which sign none, say
  `replays: accepted` instead. The secret is read at startup, and the
  server refuses to start without it. A provider's payload may carry
  fields the body type does not declare; they are skipped. `body Bytes`
  on any route is the raw body, unchanged. A server built with
  `corvid build --target server` checks a delivery the same way and gives
  the same answers; a native library build refuses a verified route by
  name, because its host hands requests on with no check.
  With a `traces:` block, a verified delivery's check is recorded as
  `webhook.verified` in the run that handles it, right after the request.
  A refused delivery is not a run: it is one `webhook.refused` line in
  that day's `refused-deliveries-YYYY-MM-DD.jsonl` in the traces
  directory, with the route, scheme, delivery id and error, never the
  payload or the signature. A day's file records at most 1,000 refusals,
  then one line counts the rest, so forged requests cannot fill the disk.
  `keep:` removes old days' files as it removes runs. `corvid serve` and
  a built server record every delivery the same way.
- `@upload(max_mb: 500, mime: "video/mp4", disk_over_mb: 16)` holds a
  file larger than 16 MB in a private temporary file instead of memory,
  so many large uploads at once do not exhaust the server. The file is
  deleted when the request ends, and `size()`, `bytes()` and `text()`
  work as for a file in memory. The threshold must be below `max_mb`.
  Without it, nothing a person sends is written to disk. The files live
  under `CORVID_SERVE_DATA_DIR/uploads`, or a per-user directory under the
  system's temporary directory. A directory the server cannot make
  private refuses to start. **Narrowed for now:** Windows refuses to start
  with `disk_over_mb` (its directory check is not built), a record field's
  `@upload` refuses it, and a connector reads a held file whole to send it.
  The roadmap holds each.

The typechecker enforces:

- The declared `uses` row matches the body's actual effect
  composition (otherwise the route fails to compile).
- A route that can reach `approve` is authenticated and declares its
  complete reviewer/risk/data/expiry/cost/reversibility policy.
- Dangerous tools called from the body have a matching `approve`
  in lexical scope (otherwise the route fails to compile under
  `approval.dangerous_call_requires_token`).
- Body types are `serde`-roundtrippable (otherwise the codegen
  fails).

### How long a request may run

A server says how long each of its requests may run:

```corvid
type Notes:
    text: String

agent summarize(text: String) -> String:
    return text

traces: none

server shop:
    timeout: 30s

    route GET "/stock" -> json Int:
        return 12

    route POST "/summaries" body Notes -> json String:
        timeout: 120s
        return summarize(body.text)
```

- The clock starts once the request is read and stops when its answer
  starts. A streamed answer is held to the limit for its first item, then
  for each wait between items; one past it ends with
  `event: failed` and the same code and sentence. Time the caller takes
  to read does not count.
- A request past its limit is answered `504` with
  `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}`,
  and its run is recorded as failed with that sentence. The program is
  stopped between two steps, even in a loop that calls nothing. An
  `atomic` block still open at the limit rolls back. One whose commit has
  already begun finishes it, and the program stops right after, so its
  writes are kept. What was done stays done, and no `try` in the
  program sees the stop. A call with an `Idempotency-Key`
  keeps that answer for its retries. A browser is shown the sentence in a
  page, and an assistant reads it as the tool's error.
- A request waiting for a person's approval does not count that time: its
  clock starts again from zero when the person decides.
- A route's first line, or one of an action's first lines, may write its
  own `timeout:`, which replaces the server's for that one. `timeout: none`
  says there is no limit. Seconds run from 1 to 3600; work that takes
  longer belongs in a durable action (`Prefer: respond-async`) or a job.
- Every server answers every action, so an action with no `timeout:` of
  its own runs under the one its servers declare, and must write its own
  when they differ.
- A server that says nothing is warned about (W0704) and keeps what it
  did before: `corvid serve` sets no limit, and a built server ends a
  handler after `CORVID_HANDLER_TIMEOUT_MS`, 30 seconds unless set. That
  becomes an error in a release on or after 2027-06-30. A built server
  reads that setting only for a server that declares no limit, and not
  after 2027-06-30; when it is set, the server warns by name as it
  starts, and `corvid doctor` says the same.
  `corvid upgrade apply .` writes `timeout: 30s` into each such server.
- The Application Contract gives each route's and action's limit as
  `timeout_secs`, and the OpenAPI description as
  `x-corvid-timeout-seconds` with its `504`, so a page or a client can
  say how long a request may take and wait at least that long.

### JSON bodies and replies

A `body` route reads ordinary JSON, and a `json` route replies with
it, following the schema published at `/openapi.json`:

| Corvid | JSON |
| --- | --- |
| `Option<T>` field | the value, `null`, or the key left out |
| `Result<T, E>` | `{"tag": "ok", "ok": …}` or `{"tag": "err", "err": …}`; `tag` is optional in a request |
| a choice whose options carry no data | in a request, the option's name, `"Planned"`; the object below is also read. A reply writes the object: `{"tag": "variant", "type": "Column", "variant": "Planned", "fields": []}` |
| a choice with an option that carries data | `{"tag": "variant", "type": "Outcome", "variant": "Changed", "fields": [2, "Dune"]}`; only `variant` and `fields` are required in a request |
| `Grounded<T>` | `{"value": …, "sources": [...]}` in a reply; it cannot be sent in a request |

A request body is checked against its declared type before the
handler runs. A key the type does not declare, a value of the wrong
kind, a missing field, a value outside a field's rule, or a value a
`calc` rule of your own refuses returns HTTP 400. Its `refused` list
names every refused value, each in one entry of one shape, whichever
rule refused it and however it was sent:

```json
{
  "error": "invalid_body",
  "path": "lines[0].quantity",
  "rule": "Int",
  "message": "Write a whole number.",
  "expected": "Int",
  "found": "a string",
  "detail": "`lines[0].quantity`: Write a whole number. (1 more value was refused.)",
  "refused": [
    { "path": "lines[0].quantity", "in": "body", "label": "Quantity", "message": "Write a whole number.", "found": "a string", "rule": "Int", "missing": false, "value": "two" },
    { "path": "lines[0].sku", "in": "body", "label": "Sku", "message": "Write text of 1 to 12 characters.", "found": "\"\"", "rule": "len_between(1, 12)", "missing": false, "value": "" }
  ]
}
```

**What to key on.** A `400` whose body has a `refused` list is a refused
input. For each entry, a program reads `path` (which value), `in` (which
part of the request), `rule` (what refused it) and `missing` (whether
anything was sent). Those keep their meaning from one release to the
next. **Never compare `message` or `detail` to exact text.** They are
words for a person, and words for a person may be reworded in any
release ([what may change](../stability.md)). Show them; do not branch
on them.

| Key of an entry | What it is |
| --- | --- |
| `path` | Where the value sits in what was sent: `minutes`, `lines[0].quantity`. A field that has a [JSON key](../reference/field-rules.md#what-a-request-calls-a-field) is called by it, in JSON, a form and a query alike: `replyTo`, and `["reply-to"]` for a key that is not a plain name. |
| `in` | Which part of the request the value was sent in: `query` or `body`. A form is a body, and so is an action's input. A route can read a query and a body at once, and this says which one a `path` is in. A value in the route's own path is refused without a list today (`invalid_path_param`); when it has one, its entry will say `path`. |
| `label` | What a page calls the field: its `shown as`, or else the label a form draws from its name (`due_date` is `Due date`). For a value inside a list or a record, the label of the field at the end of the path: `lines[0].quantity` is `Quantity`, and an item of a list, `days[1]`, has the list's label. Empty when the whole body or query is refused, which names no field. A page of your own shows it beside `message`. |
| `message` | One whole sentence for a person that says what to write there: `Write a number between 1 and 6.`, `Fill this in.`, or your own words where the rule has `else "..."`. It is the same sentence for a JSON body, a form, a query and a flag of `corvid act`. It never names the field, shows the value, or names a type or a `calc`, so a page can put it under the field as it is. A rule of your own with no `else` says `This value is not accepted.` |
| `found` | What was sent there. |
| `rule` | What refused it, as the source writes it: `between(1, 120)`, `web_address`, or the expected type. For a developer and a log, and what a program branches on; not shown to a person. |
| `missing` | `true` when nothing was sent there: a required field left out. `false` for a value that was sent and refused. Read this, and not the words of `found` or `message`, to tell the two apart. |
| `value` | What was sent there, as JSON: a number is a number and text is text, never JSON inside a string. A form's or a query's value is the text that was typed. The one key that can be left out; see below. |

`value` is left out in four cases, and a caller must not take its
absence to mean that nothing was sent (`missing` says that):

- Nothing was sent there.
- The value is a `Secret`, or the type at that place can hold one
  anywhere inside it. A record with a `Secret` field that is refused as a
  whole is not sent back, and neither is a list of such records. A field
  beside the `Secret` that is refused on its own is.
- It is longer than 200 characters of JSON.
- The key is one the type does not declare, or was given two values. No
  type has read what it holds, so it is not sent back.

Two more things to know about it:

- When a `calc` rule of your own refuses a record that has a `Secret`
  inside it, `value` is the record with `"<redacted>"` in the `Secret`'s
  place, as `found` shows it. A `Secret` field a rule refuses on its own
  has no `value`. Text that is exactly `<redacted>` is treated the same
  way and is left out.
- A list sent in a form or a query that its rule refuses as a whole
  (`len_between(1, 2)` with three items) has the items as they were read
  into their type: `[1, 2, 3]` for a list of `Int`, not `["1", "2", "3"]`.
  One refused text is always the text as typed.

This answers `{"lines": [{"quantity": "two", "sku": ""}]}` sent to a
route whose `Line` has `quantity: Int` and `sku: String where
len_between(1, 12)`. Inside a list, the first item with a refused value
is the last one read. The list is in the order the values are read,
whichever kind of rule refused each.

`detail` is one line for a log or a terminal, made from the list: the
first entry's `path` in code marks, its `message`, and how many more
values were refused. It is the same line whichever rule refused the
first value. It names the field as a program does, by its path; a page
names it by `label`. When the whole body is refused there is no path,
and `detail` is the sentence alone: `Send an object.`

Beside the list, three keys say what its first entry says: `path`,
`rule` and `message` are that entry's own, value for value. They are
there whenever a value is named, whatever refused it (its type, a
built-in rule, a `calc` rule of your own) and however it was sent (JSON,
a form, a query, one of an action's several inputs). A caller that reads
only the top of an answer finds the field to mark and the sentence to
show; one that wants every refused value reads the list.

Four more keys outside the list are older than it. Each is written only
for one kind of refusal:

| Key | Written when the first value was refused by | What it holds |
| --- | --- | --- |
| `expected`, `found` | its type or a built-in rule, however it was sent | what was expected there and what was found, in words: `a number between 1 and 6`, `0`, `a string`, `no value (the field is missing)` |
| `parameter` | the same, in JSON to an action with several inputs | the input's name. `path` is the place in what was sent, `line.quantity`; `parameter` is `line` |
| `field` | a `calc` rule of your own | the field by the type that declares it: `Order.sku` |

`expected` says the same words however the value arrived: `seats=0` in a
form or a query and `{"seats": 0}` in JSON are both told `a number
between 1 and 6`, text that is not a number is told `Int`, and an option
a choice does not have is told `one of Small, Large`. `found` is in the
words of whatever read the value. For a form's or a query's text it is
the text as it was sent (`0`, `two`), or what a rule measured for a list
(`a list of 3 items`). For JSON it is the JSON reader's description
(`0`, `a string`, `"Huge"` with its quotes). A field left out is `no
value (the field is missing)` either way; in JSON to an action with
several inputs it is `no value (the parameter is missing)`.

Do not rely on the older keys being there: read `path`, `rule` and
`message`, or the list. An answer never mixes kinds: when a `calc` rule
refused the first value and a later value is of the wrong kind, there is
no `expected`, `found` or `parameter` outside the list, because they
would describe the later value.

A refusal of the whole request names no value: an action's input that is
not an object or has a key that is none of its inputs, text that is not
form data, a value in the route's own path. It has `error` and `detail`
and nothing else.

**The `error` code** says how the refused values were sent. Key on a
`400` with a `refused` list, as above; the code is for a log.

| The values were sent in | `error` |
| --- | --- |
| a route's path | `invalid_path_param` |
| a route's query | `invalid_query` |
| a route's JSON body | `invalid_body` |
| a form, to a route or an action | `invalid_form` |
| JSON to an action that takes several inputs, or one input that is not a record | `invalid_input` |
| JSON to an action that takes one record, when its type or a built-in rule refuses any value | `invalid_body` |
| JSON to an action that takes one record, when only `calc` rules of your own refuse | `invalid_input` |

**A form carries the fields it declares.** A posted form with a field
nobody declared is refused by the field's name, as a JSON body with an
undeclared key is: `extra=1` answers `"detail": "`extra`: This is not a
field of what is expected here."`. So a misspelt field, or a page still
sending one you renamed, is told and not dropped in silence. What was
typed into it is not sent back, and its entry comes after the ones for
fields the form does have. The fields Corvid's own forms add
(`corvid_csrf`, `corvid_form`, `corvid_back`) go through. In a form you
write by hand, a button with a `name` is a field too: leave the name out,
or declare it. A query is not held to this: a link gathers parameters as
it is shared (`utm_source`, `fbclid`), and the person who follows it
cannot take them out, so a parameter your route does not declare is
ignored. Nor is a `verified` route, whose provider adds fields without
notice.

**JSON says one thing under each key.** `{"title": "", "title": "Dune"}`
gives `title` two values, and is refused by that key wherever in the body
it is: `"detail": "`title`: Give one value here."`, the sentence a form
with `title` twice is told. A proxy or a log that reads the first value
would otherwise see one thing and your program another. Its entry says
`"rule": "one value"` and `"found": "2 values"`, never the values, and
nothing else in the body is read. The same holds for an action's JSON, an
assistant's call, a person's grant to an assistant, `corvid act --json`
and the payload of `corvid jobs enqueue`. It does not hold for a
`verified` route, whose provider signs every byte, nor for text your
program reads itself with `T.from_json`: both take the last value.

Route types do not need to be `public` to appear in the published
schema. The [JSON reference](../reference/stdlib/json.md#public-json-mapping)
defines the complete mapping.

## Building and running

```sh
corvid build src/main.cor --target=server
./target/server/main_server
```

The build prints `built: src/main.cor -> target/server/main_server`
(`main_server.exe` on Windows) and that file is the server: run it,
there is no second build step. Building it needs Rust, and
`corvid build --target=server` says so, with the line that installs
it, when Rust is missing; running the built server does not.

The server listens on `127.0.0.1:8080` by default. Set `CORVID_HOST`
and `CORVID_PORT` to change that: `CORVID_HOST=0.0.0.0 CORVID_PORT=9090
./target/server/main_server` listens on every interface, port 9090.
The [CLI reference](../reference/cli.md#built-servers) lists what a
built server answers and the settings it needs at start.

The Rust project the build writes and compiles also lives under
`target/server/` (`Cargo.toml` and `src/main.rs`), so you can read
what the server is made of.

## Operational concerns

| Concern | Where it lives |
|---|---|
| Auth + sessions + API keys | [`auth.md`](./auth.md) — `corvid auth migrate` + `corvid auth keys issue/revoke/rotate` |
| Persistence + migrations | [`persistence.md`](./persistence.md) — `corvid migrate up/down/status` |
| Background jobs + cron | [`jobs.md`](./jobs.md) — `corvid jobs run --source <path>.cor --workers=N` |
| Observability + traces + evals | [`observability.md`](./observability.md) — `corvid observe list/show/explain` |
| Connectors (Gmail / Slack / etc.) | [`connectors.md`](./connectors.md) |
| Deploy + signed attestation | the deploy + release CLI; see `corvid deploy package` + `corvid release` |

## Scope boundaries — out of scope for v1.0

- Multi-process worker pool (current shape: one server process
  per binary; horizontal scaling lives at the operator's
  load-balancer tier).
- Custom middleware injection from Corvid source (the shipped
  middleware pipeline is the renderer-fixed set; per-app custom
  middleware is post-v1.0).
- Per-route source-level CORS / rate-limit / body-limit
  configuration (today these are middleware-pipeline-fixed; the
  per-route ergonomic surface is post-v1.0).
- Long-poll HTTP. A route that returns `Stream<T>` is sent as
  Server-Sent Events, and a `live` route is served over a
  WebSocket, by `corvid serve` and by a built server alike.

## Pointers to the registry contracts

| Property | Registry id | Class | Where |
|---|---|---|---|
| Dangerous route handler requires approve | `approval.dangerous_call_requires_token` | Static | `crates/corvid-types/src/checker/` |
| Effect row propagates through route body | `effect_row.body_completeness` | Static | `crates/corvid-types/src/effects.rs` |
| Cross-tenant value refused at compile time | `tenant.cross_tenant_compile_error` | OutOfScope | not built yet |
| Routes carry signed claim manifest | `claim.audit_runnable_artifacts` | RuntimeChecked | `crates/corvid-cli/src/claim_cmd.rs` |
| Lineage IDs per request | `observability.lineage_completeness` | RuntimeChecked | `crates/corvid-runtime/src/lineage.rs` |
