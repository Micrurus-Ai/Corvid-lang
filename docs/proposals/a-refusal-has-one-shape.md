# A refusal has one shape beside its list

Status: built 2026-12-27, on `corvid serve` and on a built server. Market readiness item 677, and the part of item 225 that is about the keys beside the `refused` list. It continues [One shape for a refused input](one-shape-for-a-refused-input.md), and changes one thing that proposal decided: see [What this changes in the earlier proposal](#what-this-changes-in-the-earlier-proposal).

## What was wrong

One program, used throughout this page.

```corvid-fragment
calc is_past(day: String) -> Bool:
    return day == "2026-01-01"

type NewOrder:
    customer: String where len_between(1, 40)
    bought_on: String where is_past else "Write a day in the past."
    seats: Int where between(1, 6)

type Line:
    quantity: Int

action cancel_order(id: Int) -> Int requires anyone:
    return id

action place_order(new: NewOrder) -> String requires anyone:
    return new.customer

action move_order(id: Int, line: Line, note: String) -> Int requires anyone:
    return id

server shop:
    route POST "/orders" form NewOrder -> html:
        return body.customer

    route POST "/orders.json" body NewOrder -> json String:
        return body.customer

    route GET "/price" query NewOrder -> json String:
        return query.customer

    route GET "/seats/{row: Int}" -> json Int:
        return path.row
```

The reference says the keys beside the `refused` list describe its first entry (readiness 221). Every answer below was read from `corvid serve` on `main` at `eddef54c4`, the entries shortened to their `path`.

| Sent | `error` | Keys beside the list | `refused[0].path` |
| --- | --- | --- | --- |
| `{"id":"two"}` to `cancel_order` | `invalid_input` | `path: ""`, `parameter: "id"`, `expected`, `found` | `id` |
| `{}` to `cancel_order` | `invalid_input` | `path: ""`, `parameter: "id"`, `expected`, `found` | `id` |
| `{"id":1,"line":{"quantity":"x"},"note":"n"}` to `move_order` | `invalid_input` | `path: "quantity"`, `parameter: "line"`, `expected`, `found` | `line.quantity` |
| `customer` empty, as JSON to `place_order` or `/orders.json` | `invalid_body` | `path: "customer"`, `expected`, `found` | `customer` |
| `bought_on` "tomorrow", as JSON to `place_order` | `invalid_input` | `field: "NewOrder.bought_on"`, `rule`, `message` | `bought_on` |
| the same to `/orders.json` | `invalid_body` | `field`, `rule`, `message` | `bought_on` |
| `bought_on` "tomorrow" and `seats` 0, as JSON to `place_order` | `invalid_body` | `field`, `rule`, `message` | `bought_on` |
| `bought_on` "tomorrow", in a form or a query | `invalid_form`, `invalid_query` | `field`, `rule`, `message` | `bought_on` |
| `seats` 0, in a form or a query | `invalid_form`, `invalid_query` | none | `seats` |
| `[1]` to `cancel_order`; a key that is no parameter; `/seats/x` | `invalid_input`, `invalid_input`, `invalid_path_param` | none, and no list | |

So a caller that reads the top of an answer to find the field met four shapes:

1. **A `path` that is not the entry's.** For one of an action's several parameters, `path` was the place inside the parameter: empty when the value is the whole parameter (readiness 677), and `quantity` where the entry says `line.quantity`. A client that marked a field by the top-level `path` marked none, or looked for `quantity` in an input that has no such key at the top.
2. **No `path` at all** when a rule of the program's own refused the first value. The field was there only as `field: "NewOrder.bought_on"`, by a type name the caller never sent.
3. **No keys at all** for a form's or a query's value that a built-in rule refused.
4. **`rule` and `message`** only for a rule of the program's own, and `message` only when the rule has `else "..."`.

The OpenAPI document described the first shape only. Its schema for a `400` allows no other key, so the `field`, `rule` and `message` of the second shape were sent and not described.

## The decision

**Beside the list, `path`, `rule` and `message` are always written, and each is the first entry's own.** Whatever refused the value (its type, a built-in rule, a rule of the program's own) and however it was sent (JSON, a form, a query, one of several parameters), these three keys have the values `refused[0]` has. One function writes them, by copying them from the entry it has just written, and both servers answer through it: `RefusedInput::to_json` in `corvid-public-json`.

The answers to the table's rows now, the entries shortened:

```json
{ "error": "invalid_input", "detail": "`id`: Write a whole number.",
  "path": "id", "rule": "Int", "message": "Write a whole number.",
  "parameter": "id", "expected": "Int", "found": "a string",
  "refused": [{ "path": "id", "rule": "Int", "message": "Write a whole number." }] }
```

```json
{ "error": "invalid_input", "detail": "`bought_on`: Write a day in the past.",
  "path": "bought_on", "rule": "is_past", "message": "Write a day in the past.",
  "field": "NewOrder.bought_on",
  "refused": [{ "path": "bought_on", "rule": "is_past", "message": "Write a day in the past." }] }
```

```json
{ "error": "invalid_query", "detail": "`seats`: Write a number between 1 and 6.",
  "path": "seats", "rule": "between(1, 6)", "message": "Write a number between 1 and 6.",
  "refused": [{ "path": "seats", "rule": "between(1, 6)", "message": "Write a number between 1 and 6." }] }
```

### Which keys, and why these three

They are the keys that were already beside the list for one kind of refusal or another and have a namesake in an entry with one meaning: where the value sits, what refused it, and the sentence for a person. A caller that reads only the top of an answer needs exactly those to mark a field and say what to write.

- `in`, `label`, `missing` and `value` stay in the entry alone. They were never beside the list, and the entry is the place to read a refusal in full. The top repeats what a caller needs to find and name the first field, not the entry.
- `found` is not one of them. Beside the list it is the decoder's own words, and for a field left out they differ from the entry's: `no value (the field is missing)` beside the entry's `nothing`. Making the two equal would change a value under a caller that reads it, for nothing a caller needs: `missing` says it.

### The older keys

Four keys beside the list are older than the list, belong to one kind of refusal each, and stay exactly as they were, value for value:

| Key | Written when the first value was refused by | What it holds |
| --- | --- | --- |
| `expected`, `found` | its type or a built-in rule, in JSON (and, since 2026-12-29, in a form or a query: [below](#expected-and-found-for-a-forms-and-a-querys-text)) | the decoder's words for what it expected and found |
| `parameter` | the same, in one of an action's several parameters | the parameter's name |
| `field` | a rule of the program's own | the field by its declaring type, `NewOrder.bought_on` |

They are listed in one place, `OLDER_KEYS`, beside the three that are always there, `BESIDE_THE_LIST`. A test holds that, apart from the older keys, every kind of refusal has the same keys.

### The `error` codes

Unchanged. A code keeps its meaning, and changing the value a caller keys on is a change of meaning that is the owner's to approve (slice 6 of the earlier proposal). What this proposal does is say exactly when each is used, in the guide, from the one table that decides it (`error_code` in `refused_input.rs`):

| A value sent in | `error` |
| --- | --- |
| a route's path | `invalid_path_param` |
| a route's query | `invalid_query` |
| a route's JSON body | `invalid_body` |
| a form, to a route or an action | `invalid_form` |
| JSON to an action that takes several parameters, or one that is not a record | `invalid_input` |
| JSON to an action that takes one record, when its type or a built-in rule refuses any value | `invalid_body` |
| JSON to an action that takes one record, when only rules of the program's own refuse | `invalid_input` |

The last two rows are the flip the earlier proposal removes when the owner approves it. Until then the guide says what is true before and after: key on a `400` with a `refused` list, not on the code.

### A refusal of the whole request

An answer that names no value (an input that is not an object, text that is not form data, a key that is no parameter, a path value) has `error` and `detail` and nothing else, as before. It has no first entry to describe. A `refused` list for these is still open under item 225.

## What changes for a caller

| | Before | Now |
| --- | --- | --- |
| `path`, the whole of one of several parameters refused | `""` | the parameter's name, `id` |
| `path`, a value inside one of several parameters | the place inside it, `quantity` | the place in what was sent, `line.quantity` |
| `path`, a rule of the program's own first | not written | the entry's `path` |
| `path`, `rule`, `message`, a form's or a query's text | not written | the entry's |
| `rule`, `message`, a built-in rule or a type, in JSON | not written | the entry's |
| `message`, a rule of the program's own with no `else` | not written | `This value is not accepted.` |
| `expected`, `found`, `parameter`, `field` | as the table above | the same |
| `error`, `detail`, every entry of `refused` | | the same |

## Stability

Read against [what may change, and how you will be told](../stability.md).

- **"Behaviour that contradicts the reference. That is a bug and is fixed, even if a program came to rely on it. The release notes say so."** The first two rows. The guide says the keys beside the list describe its first entry; an empty `path`, or `quantity` for the entry `line.quantity`, did not. The release notes carry both, old beside new.
- **"Output meant for programs keeps its field names; fields may be added."** Every other row adds a key where there was none. No key is removed or renamed, and no key that was written has another value, apart from the two `path` rows.
- **"An error code keeps its meaning."** No `error` code changes.

Run against this repository's programs: the tests that held the old values are `serve_actions.rs` (the empty `path`, written out in an expected body), `serve_calc_rules.rs` and `native_route_calc_rules.rs` (no `path` beside a rule's refusal, no `message` for a rule with no `else`, no `rule` beside a decoder's refusal). No example, recipe, page script or generated client reads a key beside the list: Corvid's own pages, `corvid act` and the refused form read the entries and `detail`.

## Three tiers

- **What the backend knows that the others can use.** It writes the entry, so it knows the first field's place, rule and sentence in one form. Writing the top from the entry gives every caller the same three facts without a second derivation.
- **What the interface gives a person for free.** Corvid's own pages already read the entries. A page a developer writes by hand, which often reads only the top of an error, now finds the field to mark and the sentence to show whatever refused the value.
- **What an assistant can do with it, safely.** A tool call refused for a wrong argument reads `path` and `message` at the top and corrects the argument it sent, the same way for a parameter as for a record's field. Nothing new is exposed: every value written beside the list is already in the list.

One definition reaches all three: the entry. The measure is the number of sets of keys a caller meets beside the list for one refused value: four before (the decoder's, the decoder's with a `path` that is not the entry's, a rule's, none), one now, with the older keys beside it.

## What this changes in the earlier proposal

[One shape for a refused input](one-shape-for-a-refused-input.md) decided, in its section (b), that the top would not repeat the first entry, because two of an entry's names were taken at the top with other meanings (`found`, and `message` only for a rule of the program's own), and because `refused[0]` is the one obvious place to read it. Its slice 6 retires every key beside the list.

Two things have happened since. Slice 3 gave `message` one meaning everywhere, so the top-level `message` and the entry's are the same sentence. And testers read the top of an answer, as the guide's own first example invites, and found it wrong for a parameter and different by kind of rule. Until slice 6 is approved and its period has run, the keys beside the list are there, a caller reads them, and they have to be right and the same for every kind of refusal. This proposal makes them so without taking a position on slice 6: the three keys are written in one loop and the older ones in one match, and removing either later is one deletion. `found` is left out for the reason the earlier proposal gave.

## Native code

Nothing differs. A built server links `corvid-public-json` and writes every refused input through the same `to_json_text`. No file of the built server's own changes. The test sends each request to `corvid serve` and to a built server and compares the two answers whole.

## The contract and the clients

The OpenAPI document's schema for a refused input is projected from the bodies the writer really writes. It now projects one sample of each kind (the decoder's in a parameter, a rule of the program's own, request text), so every key any of them writes is described: `path`, `rule` and `message` beside `error`, `detail` and `refused`, and the four older keys. Only `error` and `detail` are required, since a refusal of the whole request has no more. A test holds that every key a sample writes is in the schema and that the schema has no key outside the documented sets.

The generated TypeScript and Python clients do not type a refused input today: the Python client raises `CorvidHTTPError` with the body as it was sent, and the TypeScript client hands the body back untyped. They describe nothing that could be wrong, and nothing in them changes. A typed refused input in each client is slice 5 of the earlier proposal and stays open.

## Tests

- `corvid-public-json`: `the_keys_beside_the_list_are_the_first_entrys_however_it_was_refused`, every kind of refusal crossed with every way of arriving; the table of every shape's bytes, with the new keys.
- `corvid-abi`: `a_refusals_schema_describes_every_key_any_refusal_writes`.
- `corvid-cli`: `a_refusal_says_one_sentence_on_both_servers`, which now also holds, for each of its requests on both servers, that `path`, `rule` and `message` beside the list are the first entry's and that the keys are the same set; with a request for a parameter of the wrong type.

## `expected` and `found` for a form's and a query's text

Added 2026-12-29, market readiness item 881, on `corvid serve` and on a built server.

**What was wrong.** A tester sent one refused value three ways and compared the tops of the answers. `{"seats": 0}` answered with `expected` and `found` beside the list; `seats=0` in a form or a query answered without them. The table of older keys above said so ("in JSON"), and a caller that read the pair for one way of sending found nothing for the other two.

Read from `corvid serve` on `main` at `08799f060`, the keys beside the list for `seats: Int where between(1, 6)`, `size: Size` (a choice of `Small` and `Large`) and `floor: Option<Int>`:

| Sent | JSON body | Form or query, before | Form or query, now |
| --- | --- | --- | --- |
| `seats` as `0` | `expected: "a number between 1 and 6"`, `found: "0"`, `rule: "between(1, 6)"` | no `expected`, no `found` | `expected: "a number between 1 and 6"`, `found: "0"` |
| `seats` as `two` | `expected: "Int"`, `found: "a string"`, `rule: "Int"` | neither | `expected: "Int"`, `found: "two"` |
| `seats` left out | `expected: "Int"`, `found: "no value (the field is missing)"` | neither | the same two as JSON |
| `size` as `Huge` | `expected: "one of Small, Large"`, `found: "\"Huge\""`, `rule: "one of Small, Large"` | neither, and `rule: "struct"` | `expected: "one of Small, Large"`, `found: "Huge"`, `rule: "one of Small, Large"` |
| `size` left out | `expected: "Size"`, `rule: "Size"` | neither, and `rule: "struct"` | `expected: "Size"`, `rule: "Size"` |
| `floor` as `two` | `expected: "Int"`, `rule: "Int"` | neither, and `rule: "Option<Int>"` | `expected: "Int"`, `rule: "Int"` |

**The decision.** The pair is written whenever the first value's type or a built-in rule refused it, however it was sent. One function makes it for every kind of refusal, `Refused::expected_and_found`, and `RefusedInput::to_json` writes what it gives.

- **`expected` is the decoder's own words for the same refusal.** A built-in rule expects what it allows: the reason a text refusal carries (`Why::Rule`) already holds those words, and they are the decoder's by construction, since both come from `Refinement::in_words`. A choice expects `one of` its options, from one function the decoder now calls too (`refusal_words::one_of`). Anything else expects the type, by the name the decoder gives it. So a client reads one `expected` whatever way the value arrived. A test holds it row by row over the table of every sentence.
- **`found` is the text as it was sent,** or for a list what the rule measured, which is what the entry's `found` already says. It is not made equal to JSON's `found`: JSON's is a description by the JSON reader (`a string`, `"Huge"` with its quotes), and a form has no JSON kinds to describe. Showing the text is the more useful of the two, and nothing new is shown: the same text is in the entry's `found` and `value` already.
- **A field left out says what JSON says:** `no value (the field is missing)`. The words are one constant, `FIELD_MISSING`, which the decoder uses. An action's parameter left out of a form says the same, since in a form it is a field; in JSON to an action with several inputs it stays `no value (the parameter is missing)`.
- **A rule of the program's own has neither key,** in a form as in JSON. It has `field`.
- **Nothing here can show a secret.** A `Secret` cannot be a form's or a query's field (`text_shape` gives it no shape, and the checker refuses the declaration), so no text refusal is of one. For JSON the decoder's `found` for a `Secret` is the kind (`a string`), never the value, and is unchanged.

**A fault found on the way, fixed with it.** Both servers named the type of a refused text with `Type::display_name`, which calls every declared type `struct` and keeps the `Option`. So an entry's `rule`, the key a program branches on, said `struct` for a choice and `Option<Int>` for an optional number, where a JSON body's refusal of the same value said `one of Small, Large`, `Size` and `Int`. Without the fix the new `expected` would have said `struct` too. Both servers now name the type through one function, `corvid_public_json::text_type_name`, which is the decoder's own naming (`type_name`), and `Refused::text_refused` says a choice's options as the decoder does.

**Alternatives considered.**

- *Carry the decoder's `expected` through both servers' readers of text, as a new argument.* It changes six call sites in two crates for a value that can be derived, in one place, from what each refusal already carries. Rejected under "one implementation of each piece of logic": the derivation is the single copy.
- *Write the pair for a rule of the program's own too.* JSON does not, and the earlier decision is that the top never mixes kinds.
- *Add `expected` to each entry of `refused`.* That is the larger change the earlier proposal keeps for its later slices, and it needs the generated clients, which read every key of an entry.

**Stability.** "Output meant for programs keeps its field names; fields may be added." Two keys are added to answers that had none; nothing is removed or renamed. The `rule` values in the last three rows change under "behaviour that contradicts the reference is a bug and is fixed": the guide says `rule` is the rule as the source writes it or the expected type, and that an entry has one shape however the value was sent. The release notes list each old value beside the new one.

**Three tiers.** The backend already knew what it expected: the rule's own words. The interface gets nothing new to draw, since Corvid's pages read the entries. A caller that is a program, an assistant correcting a tool call among them, reads `expected` and `found` at the top the same way for a form, a query and JSON, where it had to know which way it had sent the value.

**Native code.** A built server writes a refused input through the same `to_json_text`, so the pair needs nothing of its own there. The naming fix changes one line in each of `route_runner_exports.rs` and `action_endpoint_exports.rs`: the type's name comes from `text_type_name`.

**The contract and the clients.** The OpenAPI schema already described `expected` and `found` as optional strings beside the list, so the document does not change. No entry has a new key, so the generated clients, which read entries, need nothing.

**Tests.** `corvid-public-json`: `expected_and_found_are_beside_the_list_however_the_value_was_sent`, `text_not_of_its_type_is_refused_by_what_a_json_value_is`, `a_forms_text_is_told_what_a_json_bodys_value_is_told_was_expected` over every row of the table of sentences, and the bytes of each shape. `corvid-cli`: `what_was_expected_and_found_is_said_however_a_value_arrives` sends seven refused values five ways to both servers and compares the answers whole.

**Still open.** A list sent in a form or a query whose item is not of its type is refused as the whole field and found as its first text, even when a later text is the one that is no value: `days=1&days=x` for a `List<Int>` answers `found: "1"`, `value: "1"` and `rule: "List<Int>"`, where JSON names the item, `days[1]`, and says `Int`. That was so before this change, in the entry; `found` beside the list now repeats it.

## Out of scope

- One `error` code, and retiring the older keys and `found`: slice 6 of the earlier proposal, the owner's.
- A `refused` list on a refusal of the whole request, and for a value in a route's path.
- A typed refused input in the generated clients.
