# One answer for every refused value

Status: proposed 2026-12-16; read and agreed by the session that owns native code the same day. Readiness items 166 and 168, found by three testers on 0.2.4. Slice 1 adds to what a refusal carries and changes nothing a program reads today, so it is built without waiting. Slice 3 retires the old keys and is a change of meaning: **it needs the owner's approval in writing before it is built**, and nothing in this page schedules it before 1.0.

## What is wrong today

A program sends a value its types refuse. What it gets back depends on which rule refused the value and how the value arrived.

| The value | Arrived as | Answer today |
| --- | --- | --- |
| `minutes: 500` where `between(1, 120)` | JSON to a route | `{"error":"invalid_body","path":"minutes","expected":"...","found":"...","detail":"..."}` |
| the same | JSON to an action | `{"error":"invalid_input","parameter":"...","path":"minutes","expected":"...","found":"...","detail":"..."}` |
| `link: "ftp://x"` where `web_address else "Start the link with https://"` | JSON | `{"error":"invalid_input","field":"NewItem.link","rule":"web_address","message":"Start the link with https://","detail":"..."}` |
| either | a form | `{"error":"invalid_form","detail":"..."}` and nothing else |

So a program that reads refusals handles three shapes. The field is `minutes` in one and `NewItem.link` in another: one is where the value sits in what was sent, the other is where the field is declared. A form's answer names no field at all.

And only the first refused field is named. A form with three bad values is told about one, corrected, sent again, and told about the next.

## The decision

**Every refusal of a value carries a `refused` list: one entry for every refused field, each in one shape, whichever rule refused it and however the value arrived.**

```json
{
  "error": "invalid_input",
  "detail": "3 values were refused: `minutes`, `link`, `title`",
  "refused": [
    { "path": "minutes", "message": "must be between 1 and 120", "found": "500", "rule": "between(1, 120)" },
    { "path": "link", "message": "Start the link with https://", "found": "\"ftp://x\"", "rule": "web_address" },
    { "path": "title", "message": "is required", "found": "nothing", "rule": "String" }
  ]
}
```

One entry has four fields, always present:

| Field | What it is |
| --- | --- |
| `path` | Where the value sits in what was sent: `minutes`, `lines[0].quantity`, `order.sku`. A form's field name is its path. Never the declaring type's name. |
| `message` | What to tell a person, without the field's name in it. The author's own words where a rule has `else "..."`; Corvid's words otherwise. |
| `found` | What was sent there, as the refusal already shows it today. A secret is never shown: `found` says `a secret`. |
| `rule` | What refused it, as written in the source: `between(1, 120)`, `not_blank`, the calc's name, or the expected type's name for a wrong kind of value. |

`error` keeps saying how the value arrived (`invalid_body`, `invalid_input`, `invalid_form`, `invalid_query`), so a program can still tell which part of its request was wrong. `detail` stays one sentence for a log or a terminal.

## What follows from one rule

1. **One function makes the list.** It lives where the decoder is, in `corvid-public-json`, beside `JsonDecodeError`; a rule's refusal is added through `action_calls::rule_refusal`, the one place that words it since 2026-12-16. `corvid serve`, a built server's route runner, `corvid act` and the assistant endpoint all answer from it.
2. **The decoder collects.** Today it stops at the first field it refuses. It gains a way to go on and report every field of the value, with a limit of 50 entries so a hostile body cannot make a large answer; past the limit the last entry says how many more there were. A value whose shape is wrong at the top (not an object, not JSON) is still one entry.
3. **A rule of one's own runs on every field that decoded.** A calc rule needs the value to exist, so a field of the wrong kind is reported by the decoder and its rule is not run; the other fields' rules are.
4. **A form reads the same list.** The page that brings a refused form back (the proposal "A refused form comes back", slice 2, in pull request 720) puts each `message` beside the field at its `path`. That page needs every refused field at once to be worth showing, which is why the two are designed together.
5. **An assistant reads the same list.** A tool call refused for three arguments is told all three, so it corrects them in one more call and not three.
6. **The contract describes it.** The OpenAPI document and the application contract describe a `400` for a refused value as this shape, once, and each generated client gets a typed `refused` list.

## Three tiers

- **The backend** knows every rule on every field. It is the one place that can say all of what is wrong.
- **The interface** gets, for free, what every form library makes a developer build: each message beside its field, all at once, in the author's words.
- **An assistant** gets a typed list it can act on in one step, and the same list a person's form shows, because it is the same action.

One definition (the field's rule in the type) reaches all three, and the measure is round trips: three bad values cost one refusal where they cost three.

## What does not change in slice 1

Every key a refusal has today stays, with today's meaning, describing the first entry of the list: `path`, `expected` and `found` for a decoder's refusal; `field`, `rule` and `message` for a rule's; `parameter` for an action's. A program written against 0.2.4 reads what it read. `refused` is added. A form's answer, which had only `detail`, gains `refused` and loses nothing.

That makes slice 1 an addition under [what may change](../stability.md), not a change of meaning.

## Alternatives considered

- **Change the shape in one step.** Simpler to describe and it breaks every program that reads `path` or `field` today, including the testers'. Refused.
- **Keep three shapes and document them.** It is the least work and leaves a developer writing three branches for one idea. Two testers asked why.
- **Stop at the first field, in one shape.** It fixes 166 and not 168, and the page that brings a form back would show one message at a time.
- **Name the field by its declaring type (`NewItem.link`) everywhere.** A caller knows what it sent, not what the author named the type. A list of two records of one type could not say which one.
- **A map from path to message** in place of a list. A list keeps the order of the form and can hold two refusals of one path later; a map cannot.

## Native code

Designed for both from the start. The list is made in `corvid-public-json` and the runtime, which a built server links; nothing in it needs the interpreter. A built server's route runner already answers `invalid_body`, `invalid_form` and `invalid_query` through the same decoder, so it gets `refused` by calling the same function. A calc rule of one's own is not run by native code yet, and a program with one is refused by `corvid build` by name; when native code runs such rules, its refusals join the list through the same function. One test sends the same bad request to `corvid serve` and to a built server and compares the two answers.

### Settled with the session that owns native code (2026-12-16)

A built server collects every refused field too; no narrowing is needed. It decodes through the same decoder, with its own builder of values, and the decoder already tells the builder to discard what it built before a failure. Three conditions keep that true:

1. **Everything built after the first refusal is discarded.** The whole value is refused in the end, so each value the collecting decoder builds for a later field is handed back to the builder. A test proves it on a built server: a body with several refused fields, some after fields that decode to a string, a nested record or a list, run with the allocation counter on, requiring allocations to equal releases.
2. **A refusal that comes back from the builder is one of the decoder's own.** In native code a refined field is refused where the record is built, not in the decoder's type check. The collecting path records it, discards and goes on.
3. **The limit of 50 stops the building, not only the reporting.** Past it the decoder stops reading fields, so a hostile body cannot make a server allocate and discard a million values.

The test that already compares the two servers' refusals holds today's sentences. Slice 1 leaves it untouched: its passing unchanged is the proof that slice 1 is an addition.

## Slices

1. **The list, added.** The collecting decoder, the one function, every refusal carrying `refused` on `corvid serve` and a built server, the test that runs both, and the backend guide's section rewritten around the list. Both halves in one piece of work.
2. **The contract and the clients.** OpenAPI, the application contract and the generated clients describe the shape.
3. **The old keys retire.** `path`, `expected`, `found`, `field`, `rule`, `message` and `parameter` at the top of a refusal are removed. A change of meaning: the owner's approval, a warning period as the stability page gives, its own heading in the release notes. Not scheduled.

## Out of scope

- The status of a refusal: `400` stays.
- An action that runs and returns an error of its own: that is the proposal "An action that fails says so in its status", and its body is the action's value.
- Refusals that are not about a value: not signed in, not permitted, waiting for approval.
- Translating messages.
