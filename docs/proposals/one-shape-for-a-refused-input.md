# One shape for a refused input

Status: proposed 2026-12-19. Nothing here is built. Market readiness item 225, with the parts of items 228, 233 and 234 that are about a refused value. It continues [One answer for every refused value](one-answer-for-every-refused-value.md), which gave every refusal a `refused` list and left the rest of the answer as it was. Slices 1 to 5 add to an answer or reword what is written for a person, and can be built without waiting. **Slice 6 changes what a caller keys on and removes keys: it needs the owner's approval in writing before it is built** (see [Questions for the owner](#questions-for-the-owner)).

## What is wrong today

One program, used throughout this page. A workshop takes sign-ups; a person signs up through a form, and an assistant or another program through the same action.

```corvid-fragment
calc is_workshop_date(day: String) -> Bool:
    return workshop_days().contains(day)

type NewSignUp:
    name: String shown as "Your name" where len_between(1, 40) and not_blank
    date: String shown as "Which Saturday" where is_workshop_date else "Write the date as 2027-03-13."
    seats: Int where between(1, 6)

action sign_up(new: NewSignUp) -> SignUp requires anyone:
    return SignUps.add(new)

server workshop:
    route GET "/" -> html:
        return ui.page("Workshop", [form_for(sign_up, "Book my place")])

    route POST "/sign-ups" form NewSignUp -> html:
        return booked_page(SignUps.add(body))

    route GET "/price" query NewSignUp -> Quote:
        return quote_for(query)
```

A caller sends `name` "Bo", `date` "tomorrow" and `seats` 0. Two values are refused: the date by a rule of the program's own, the seats by a built-in rule. What comes back depends on how the values were sent.

### The same two refused values, five ways

Each answer below is worked out from the code on `main` at `e7dfd8233`, not run. The testers' reports on 0.2.6 agree with it wherever they overlap.

| Sent as | `error` | Keys beside `refused` | The seats entry's `message` | Its `found` | The date entry's `found` |
| --- | --- | --- | --- | --- | --- |
| JSON to `POST /actions/sign_up` | `invalid_body` | `detail`, `field`, `rule`, `message` | `must be a number between 1 and 6` | `0` | `"\"tomorrow\""` |
| the same JSON with `seats` right, so only the date is refused | `invalid_input` | `detail`, `field`, `rule`, `message` | none | none | `"\"tomorrow\""` |
| a form to `POST /actions/sign_up` or `POST /sign-ups` | `invalid_form` | `detail`, `field`, `rule`, `message` | `` `0` is not a number between 1 and 6 `` | `0` | `"\"tomorrow\""` |
| a query to `GET /price` | `invalid_query` | `detail`, `field`, `rule`, `message` | `` `0` is not a number between 1 and 6 `` | `0` | `"\"tomorrow\""` |
| the page a browser's form gets back | (a page) | | under Seats: `"0" is not a number between 1 and 6.` | | under the date: `Which Saturday: Write the date as 2027-03-13.` |
| `corvid act sign_up --name Bo --date tomorrow --seats 0` | (a terminal) | | ``error: `--seats` `0` is not a number between 1 and 6`` | | ``error: `--date` Write the date as 2027-03-13.`` |

The whole answer to the first row today:

```json
{
  "error": "invalid_body",
  "detail": "`NewSignUp.date`: Write the date as 2027-03-13. (this value is \"tomorrow\", which `is_workshop_date` refuses)",
  "field": "NewSignUp.date",
  "rule": "is_workshop_date",
  "message": "Write the date as 2027-03-13.",
  "refused": [
    { "path": "date", "message": "Write the date as 2027-03-13.", "found": "\"tomorrow\"", "rule": "is_workshop_date" },
    { "path": "seats", "message": "must be a number between 1 and 6", "found": "0", "rule": "between(1, 6)" }
  ]
}
```

And to the same JSON with the date right and only the seats wrong, where the keys beside the list change with the kind of rule:

```json
{
  "error": "invalid_body",
  "detail": "at `seats`: expected a number between 1 and 6, found 0",
  "path": "seats",
  "expected": "a number between 1 and 6",
  "found": "0",
  "refused": [
    { "path": "seats", "message": "must be a number between 1 and 6", "found": "0", "rule": "between(1, 6)" }
  ]
}
```

### What differs, and where each difference is written

"Verified" means the cause was read in the code on `main`. "From the testers" means the behaviour is taken from their reports on the released 0.2.6 and the cause below is where the code says it would come from.

| # | What differs | Where it is written | Standing |
| --- | --- | --- | --- |
| 1 | Three `error` codes for one action, and the code flips: an action that takes one record answers `invalid_input` when only a rule of the program's own refuses, and `invalid_body` as soon as the decoder refuses anything. | `corvid-cli/src/action_calls.rs`: `decode_json_input` passes `"invalid_input"` to `rule_refusal`; `json_input` answers through `action_input_refusals::whole_input_refused_every`, which writes `"invalid_body"`. A built server repeats the choice in `corvid-runtime/src/ffi_bridge/decoded_rules.rs` (`hold_action_inputs`). A form is `"invalid_form"` in `decode_text_input`; a route passes `"invalid_body"`, `"invalid_form"` or `"invalid_query"` from `serve_cmd/run_route.rs`. | Verified |
| 2 | The keys beside the list are `detail`, `path`, `expected`, `found` for a built-in rule and `detail`, `field`, `rule`, `message` for a rule of the program's own. The field is `NewSignUp.date` in `field` and `date` in every `path`. | `corvid-public-json/src/calc_rule_answers.rs`: `RefusedByRule::describe_as_first` writes `field` from `slot`, the declaring type and field, and removes `path`, `expected`, `found`. `error.rs`: `JsonDecodeError::to_json` writes the other three. | Verified |
| 3 | `found` is JSON text in some entries and the text as typed in others. There is a third form: a value of the wrong kind in a JSON body is found as its kind (`a string`), a list as a count (`a list of 3 items`), a missing value as `nothing`. | `RefusedByRule.found` is public JSON text. `decode.rs`: `refinement_violation_in` uses `raw.to_string()`, and `mismatch` uses `json_kind`. `request_text.rs`: `refused_text_entry` writes the text as it was sent. | Verified |
| 4 | A built-in rule's `message` is three sentences: `must be a number between 1 and 6` (JSON), `` `0` is not a number between 1 and 6 `` (form, query, flag), `"0" is not a number between 1 and 6.` (the page). An empty number is ``` `` is not a whole number ```. | `error.rs`: `JsonDecodeError::entry` (`must be {expected}`). `request_text.rs`: `decoded_text_refused` and the `not` closure of `request_text_json`, which has no case for empty text. `corvid-runtime/src/browser_answers.rs`: `refused_field_sentence` turns code marks into quotes and adds the full stop. | Verified |
| 5 | A form's `detail` is ``form param `seats`: `0` is not a number between 1 and 6`` for one field and `Your name must be text of 1 to 40 characters that is not blank.` for another. | `corvid-runtime/src/refused_form.rs`: `labelled_sentence` rewrites the sentence only when the first refused field has a `shown as` label; `corvid-cli/src/request_text.rs` (`record_from_values`) and the built server's `text_record` both call it for `detail`. So the style depends on whether the first refused field has a label. | Verified |
| 6 | A rule of the program's own says `` `NewSignUp.date`: Write the date as 2027-03-13. (this value is "tomorrow", which `is_workshop_date` refuses) `` in `detail`, and `corvid act` prints it when that rule is the only refusal. | `corvid-ast/src/ty.rs`: `calc_rule_refusal`, the sentence for a value built inside a program, reused for a request through `RefusedByRule::sentence`. `corvid-cli/src/act_cmd.rs` prints `detail` for `TextInputRefusal::RuleRefused` and for refused `--json`. | Verified |
| 6b | The same sentence on a route's page when only a rule of the program's own refuses. | On `main` a refused route form comes back as a form whichever rule refused (`run_route.rs`), and the sentence reaches a page only through `browser_answers::failure_page`, which shows `detail` as it is: a refused query on a page load, or a form that cannot be drawn again. Whether the released 0.2.6 also showed it for a form was not checked against the tag. | From the testers |
| 7 | Under a field, a rule of the program's own reads `Which Saturday: Write the date…`, repeating the label drawn just above it. A built-in rule on a labelled field reads `Your name must be…`, and on an unlabelled field has no name at all. | `refused_form.rs`: `labelled_sentence` has two forms, `{label} must be {expected}.` and `{label}: {sentence}`, and `refused_page` puts the result both under the field and in the list at the top. | Verified; the testers described the built-in case as "does not repeat the label", which is true of an unlabelled field only |
| 7b | The returned form's button is the action's name (`Sign up`) or `Send` for a route, where the page said `Book my place`. A route's heading is the record's type name (`New sign up: two things to fix`). | `refused_form.rs`: `refused_form_page` passes `readable_label(name)`; `ROUTE_FORM_BUTTON` is `"Send"`; `refused_route_form_page` heads the page with the record's name. The label given to `form_for` is an argument on the page and reaches nothing else. | Verified |
| 8 | A choice in a reply is `{"fields":[],"tag":"variant","type":"Course","variant":"Dessert"}`. | The public JSON encoder; see [the relation to the plain-choice proposal](#relation-to-a-plain-choice-is-its-name-in-json). | Verified in the backend guide's table; not redone here |

The page and the terminal also read these answers by taking sentences apart. `refused_text_entry` gets an entry's `message` by stripping ``form param `seats`: `` off the front of a sentence. `browser_answers::refused_value_sentence` looks for `missing form param ` and `parameter ` at the start of `detail`. A missing value is `is required` in an entry, `Fill this in.` on the form and `Seats is needed.` on a failure page. Each of these is a second wording of one fact, held together by the exact text of another.

## The decision

**A refused input is one answer, written by one function from a list of typed entries. How the value arrived and which kind of rule refused it change nothing a caller reads except the one key that says so.**

```json
{
  "error": "invalid_input",
  "detail": "`date`: Write the date as 2027-03-13. (1 more value was refused.)",
  "refused": [
    {
      "path": "date",
      "in": "body",
      "label": "Which Saturday",
      "rule": "is_workshop_date",
      "message": "Write the date as 2027-03-13.",
      "value": "tomorrow",
      "missing": false
    },
    {
      "path": "seats",
      "in": "body",
      "label": "Seats",
      "rule": "between(1, 6)",
      "message": "Write a number between 1 and 6.",
      "value": 0,
      "missing": false
    }
  ]
}
```

That is the answer to the JSON, to the form and to the query, on `corvid serve` and on a built server. The form's and the query's differ in two places only: `seats` has `"value": "0"`, because a form sends text, and a query's entries have `"in": "query"`.

### (a) What a caller keys on

`400` with `"error": "invalid_input"`. One code for every refused value.

How the value arrived is not in the code. A caller knows what it sent. The same action refused for a person's form and for an assistant's JSON is one refusal, and two codes for it make every caller write the same branch twice. What a caller may not know is which *part* of its request was refused, because a route can read a path, a query and a body at once. That is a fact about one value, so it is on the entry: `in` is `path`, `query` or `body`. A form is a body. The word is the one OpenAPI uses for the same thing.

`invalid_input` is chosen because it is true of all of them and because some answers carry it already. The other three codes, and the rest of today's keys, live on through a warning period: see [Stability](#stability).

Until the code is one, there is still one thing to key on, and slice 2 makes it hold everywhere: **a `400` whose body has a `refused` list is a refused input.** Today a few refusals of the whole request (text that is not JSON, a body that is not form data) have no list; they get one entry with an empty `path`.

### (b) Keys beside the list

Three, always, whichever rule refused the first value: `error`, `detail` and `refused`.

A caller that handles the refusal reads the list; one that wants only the first reads `refused[0]`. `detail` is the first entry as one line for a log or a terminal, with the count of the rest, and is made from the list by the same function.

*Until slice 6, the keys beside the list stay, and since 2026-12-27 three of them (`path`, `rule`, `message`) are always there and are the first entry's own: [A refusal has one shape beside its list](a-refusal-has-one-shape.md). That page says why, and what it leaves for slice 6.*

The top level could instead repeat the first entry under one set of keys. It does not, for two reasons. Two of the names an entry uses are already at the top with other meanings: `found` is JSON text there, and `message` is present only for a rule of the program's own. Writing the first entry over them would change their values under the programs reading them now, silently. And a second place to read the same value is the second spelling the syntax rule refuses: with `refused[0]` there is one obvious way.

The field is called `path`: where the value sits in what was sent (`date`, `lines[0].quantity`). A caller knows what it sent and can find that place; it does not know the author named the type `NewSignUp`. The declaring type's name is in no key. A developer who wants the rule in the source has its name in `rule`.

### (c) One entry

Seven keys, all present except `value`.

| Key | What it is |
| --- | --- |
| `path` | Where the value sits in what was sent. A form's or a query's field is its name; a flag of `corvid act` is its name. Empty when the whole of that part of the request is refused. |
| `in` | Which part of the request: `path`, `query` or `body`. |
| `label` | What a page calls the field: its `shown as`, or else the label `form_for` draws from its name (`seats` is `Seats`). For a value nested in a list or a record, the label of the field at the end of the path. |
| `rule` | What refused it, as the source writes it: `between(1, 6)`, `not_blank`, the calc's name, or the type's name for a value of the wrong kind. For a developer and a log; not for a person. |
| `message` | One sentence for a person, complete, without the field's name and without the value. The author's words where the rule has `else "..."`. |
| `value` | What was sent there, as JSON: a number is a number, text is text, a form's or a query's value is the text that was typed. Left out when nothing was sent, when the field is a `Secret`, and when the value is longer than 200 characters of JSON. |
| `missing` | `true` when nothing was sent there. |

`value` replaces `found`. `found` has three encodings today, and any one encoding written into the same key would change it under someone. A new key with one meaning lets the old one stay as it is until it retires. `value` is also what an assistant and a client can use without a second parse: the thing sent, not a description of it. Nothing in an entry is JSON inside a string.

`label` is carried so that any page, Corvid's or a developer's own, can name the field as the form did, and so `message` never has to. An assistant reads the same label as the field's description in its tool schema already.

Two things were considered for an entry and left out. A *kind of rule* (built-in, of the program's own, a type) would be the distinction this proposal removes; `rule` says which rule it was to anyone who needs it. A *declaring type and field* (`NewSignUp.date`) names something the caller did not send and the author can find from `rule`.

### (d) One sentence for each built-in rule

A built-in refusal says what to write, as a sentence that stands on its own under a field, the same for JSON, a form, a query, a flag and the page. It has no field name, no value, no code marks and no type's name. The words for a rule come from one place, `Refinement::in_words` in `corvid-ast`, which the decoder already calls.

| Refused by | `message` | Today |
| --- | --- | --- |
| `between(1, 6)` | `Write a number between 1 and 6.` | `must be a number between 1 and 6`; `` `0` is not a number between 1 and 6 `` |
| `len_between(1, 40) and not_blank` | `Write text of 1 to 40 characters that is not blank.` | `must be text of…`; `an empty value is not text of…` |
| `len_between(1, 2)` on a list | `Send a list of 1 to 2 items.` | `a list of 3 items is not a list of 1 to 2 items` |
| nothing sent | `Fill this in.` | `is required`; `Fill this in.`; `Seats is needed.` |
| `Int`, sent `two` or left empty | `Write a whole number.` | `must be Int`; `` `two` is not a whole number ``; ``` `` is not a whole number ``` |
| `Decimal`, sent `12,50` | `Write an amount such as 12.50.` | `is not Decimal` (item 233, from the testers) |
| a plain choice, sent a name it does not have | `Choose one of Starter, Main, Dessert.` | `must be one of …`, with the names in code marks |
| a key the type does not declare | `This is not a field of what is expected here.` | ``must be no field (`NewSignUp` declares no `seat`)``, which names the type |

The exact words of each row are settled in slice 3 with a test per row; the form of the sentence is what is decided here.

Where the label goes: **the page puts it, and the answer carries it apart.** Under a field the page shows `message` alone, because the label is drawn directly above. In the list at the top of the page, which links to each field, it shows `label: message`. `detail` and `corvid act` name the field as a program does: `` `date`: Write the date as 2027-03-13. `` and ``error: `--date`: Write the date as 2027-03-13.`` One style for both kinds of rule in each place.

### (e) A rule of the program's own

To a person it says the author's words and nothing else: `Write the date as 2027-03-13.` A rule with no `else` says `This value is not accepted.`, where today it says ``must satisfy `is_workshop_date` ``, a calc's name shown to a person.

What a developer wants is in keys made for it: the calc's name in `rule`, the value in `value`, the place in `path`. `detail` has no type's name and no calc's name. The sentence `` `NewSignUp.date`: … (this value is "tomorrow", which `is_workshop_date` refuses) `` stays where it belongs: the runtime error for a value a program builds itself, in its own code, where the reader is the developer and the type's name is the place.

### (f) The returned form's button and heading

The button says what the page's button said, and the heading says the same words: `Book my place: two things to fix`.

The words are an argument of `form_for` on a page, so the action's declaration does not have them. The compiler does: it already lists every `form_for` and `button_for` that names an action, for the agent graph's `used_by`. From that list it writes a table of the forms the program draws, each with its target and its button's words, into the program. A form `form_for` draws carries one more hidden field, `corvid_form`, holding that form's short name in the table, as it carries the field for the forgery check today. The server that draws the form again looks the name up.

- A name that is not in the table, or no name, gets today's words: the action's name, or `Send`.
- A label that is computed when the page is drawn, not written as text in the source, is not in the table and gets today's words. The reference says so.
- The words are never read from the request. A server that drew whatever label a request carried would show a stranger's sentence on the application's own page to anyone sent a crafted link.

The refusal's JSON does not carry the button's words: a program that sent JSON drew no button. It carries each field's `label`, which is what a page of the caller's own needs.

### (g) One writer

A new file in `corvid-public-json`, `refused_input.rs`, holds the type and everything written from it:

```rust
pub struct Refused {
    pub path: String,
    pub part: Part,            // path, query or body; written as `in`
    pub label: String,
    pub by: RefusedBy,         // Missing, WrongKind, BuiltIn(rule), OwnRule { name, words }, NotAField, WholePart
    pub value: Option<serde_json::Value>,
}

pub struct RefusedInput { pub refused: Vec<Refused> }

impl Refused      { pub fn message(&self) -> String; pub fn rule(&self) -> String; }
impl RefusedInput {
    pub fn to_json(&self) -> serde_json::Value;   // the 400's body
    pub fn detail(&self) -> String;               // the one line
    pub fn schema() -> serde_json::Value;         // what OpenAPI and the clients describe
}
```

`Refused::message` is the only place a refusal is put into words. `RefusedInput::to_json` is the only place the body is written. Everything else becomes a call:

| Today | Becomes |
| --- | --- |
| `JsonDecodeError::entry` and `refused_json` (`error.rs`) | the decoder's refusals converted to `Refused` |
| `RefusedByRule::entry`, `describe_as_first`, `rules_refused` (`calc_rule_answers.rs`) | a `Refused` with `RefusedBy::OwnRule`; `AlsoRefused` keeps merging in reading order, over `Refused` values and not JSON |
| `action_input_refusals::invalid_body`, `parameter_refused`, `whole_input_refused_every`, `refused_under`, `not_an_object`, `unknown_parameter` | constructors of `RefusedInput` |
| `request_text::decoded_text_refused`, `field_text_refused`, `refused_text_entry`, `refused_rule_entry`, and the sentences inside `request_text_json` and `field_texts` | `Refused` values; no sentence is stripped to make another |
| `corvid-cli`: `request_text::TextRefused::body`, `Refusals`, `action_calls::rule_refusal` | `RefusedInput::to_json` |
| a built server: `route_runner_exports::text_refusal` and `text_refused_entry`, the `REFUSED` assembly in `action_endpoint_exports`, `decoded_rules::hold_route_value` and `hold_action_inputs` | the same call |
| `refused_form::refused_fields` and `labelled_sentence`; `browser_answers::refused_field_sentence` and `refused_value_sentence` | the page reads `label` and `message` from each entry and parses nothing |
| `act_cmd.rs` printing `detail` or an entry | one line per entry, from the entry |
| `openapi.rs`: `input_refusal_schema`, which projects one sample answer's keys | `RefusedInput::schema()` |
| the generated clients, which hand back an untyped body (`CorvidHTTPError.body` in Python) | a typed refused input read by that schema |

`calc_rule_refusal` in `corvid-ast` stays, for a value a program builds itself.

## Three tiers

- **What the backend knows that the others can use.** It knows every field's rule, its label, where each value sat and what was sent. Today it flattens that into sentences and each reader takes them apart again. With typed entries the page, the terminal, the contract and an assistant each read the same facts.
- **What the interface gives a person for free.** The form back, each field holding what was typed, one sentence under each refused field in one style, the field named as the form named it, the button saying what it said. A developer who draws their own page gets `label` and `message` and writes no table of field names.
- **What an assistant can do with it, safely.** A tool call refused for two arguments reads two entries, each with the path it sent, the value it sent and a sentence saying what to send, and corrects both in one more call. It learns nothing it could not already see: `label` is the field's description in its tool schema, `rule` is in the published contract, a `Secret` is never echoed, and a long value is not sent back. Nothing new is exposed to an assistant.

One definition reaches all three: the field's rule and label in the type. The measure is the number of shapes a caller handles for one refused input. Today, counting `error` codes, sets of keys beside the list, encodings of `found` and wordings of one built-in rule, the workshop's caller meets 4, 2, 3 and 3. After, 1 of each. A second measure, taken in slice 3: the functions that put a refusal into words. Ten today (`JsonDecodeError::entry` and `message`, `RefusedByRule::entry` and `sentence`, `decoded_text_refused`, the sentences in `request_text_json` and in `field_texts`, `labelled_sentence`, `refused_field_sentence`, `refused_value_sentence`), one after.

## Alternatives considered

- **Keep today's shapes and document them.** The backend guide does this now, with a table of which keys are beside the list by the kind of rule. The testers read it and still reported the shapes as defects, and a caller still writes the branches. It also leaves the sentences that are taken apart by their exact text.
- **Keep a code for each way of arriving, and only stop the flip.** The smallest change: an action that takes one record would always answer `invalid_body`. It still changes one value under a caller, so it needs the same notice, and leaves four codes for one idea. The part of the request is worth knowing, and `in` says it for each value, where a code can say it only once for the whole answer.
- **Repeat the first entry at the top.** Refused in (b): two of the names are taken, and it is a second way to read one thing.
- **Give `found` one encoding in place.** Whichever encoding is chosen, entries of another change silently: JSON text would turn a form's `0` into `"\"0\""`; the text as typed would turn a JSON body's `"\"ab\""` into `ab` and could no longer tell `5` from `"5"`.
- **Carry the button's words in the form and draw what comes back.** No table to compile, and a computed label would work. It draws text from a request on the application's page.
- **Declare the words on the action** (`action sign_up … shown as "Book my place"`). One definition for every form, and an assistant's tool title for free. It is new syntax, a second place to say what `form_for` already takes, and it does nothing for a route's form. Worth its own proposal if a second use appears; not needed to fix this.
- **RFC 9457 problem details as the envelope.** See below.

### RFC 9457, honestly

RFC 9457 defines `application/problem+json`: an object with `type` (a URI that names the kind of problem), `title`, `status`, `detail` and `instance`, and any members a service adds. Its own example of a validation failure adds an `errors` list whose items have `detail` and a JSON Pointer. Spring and ASP.NET write it for their own errors.

What adopting it would solve: the envelope would be one a developer from another stack has seen, and a generic client or gateway could tell an error from a result by its content type.

What it would not solve: any of the eight differences above. They are all inside the part the RFC leaves to the service: what an entry holds, how a value is shown, what the sentence says, which code is used. One writer is needed either way.

What it would cost. The content type of every refusal changes from `application/json`, which a caller checking the content type reads as a different kind of answer; Corvid's own page layer (`browser_answers::is_json`) and the generated clients are such callers. `type` is meant to be a URI that leads to a page about the problem, which means a published address kept stable for as long as any deployed application answers with it: publishing outside the repository, and the owner's to decide. And every other answer Corvid writes (not signed in, not permitted, waiting for approval, not found) is `{"error", "detail"}`; moving only refused inputs would make two envelopes, and moving all of them is a far larger change of meaning than this one.

So it is the more interoperable envelope and not the simpler change, and it is not the answer to item 225. This design does not close the door: `detail` already means what the RFC's `detail` means, `error` is a stable name as `type` is, and no key proposed here collides with one of the RFC's. A later proposal could add `type`, `title` and `status` beside `error` and serve `application/problem+json` to a caller that asks for it in `Accept`, with nothing here undone. Corvid's `path` (`lines[0].quantity`) stays as it is and not as a JSON Pointer (`/lines/0/quantity`), because a form's field name is its path and a person reads it.

## Relation to "A plain choice is its name in JSON"

[That proposal](a-plain-choice-is-its-name-in-json.md) (items 120 and 215) decides how a choice is written in a reply and read from a request. This one decides how a refusal is written. They meet in two places and neither waits for the other.

- A refused choice's `value` is what the caller sent, in whichever form it sent it: the name, or the object.
- A refused choice's `message` names the options by their names (`Choose one of Starter, Main, Dessert.`), which is the form that proposal makes the written one.

Nothing here changes how a reply writes a choice.

## Stability

Read against [what may change, and how you will be told](../stability.md). That page speaks of the language, the tools and stored data; it has no sentence for the JSON a served application answers with. The nearest rules are used below, and the gap is the first question for the owner. 0.2.6 changed refusal shapes with no release of warning and its notes said so. Nothing below does that: every key and every code a caller reads on 0.2.6 keeps its value until the period ends.

| Change | What a caller reads today | Rule of the stability page | Can old and new live side by side | What moves a caller |
| --- | --- | --- | --- | --- |
| Entries gain `in`, `label`, `value`, `missing` | four keys | "fields may be added" | Yes: nothing is removed | Regenerated clients type them. `corvid contract app --diff` lists them as additions. |
| Every refused input has a `refused` list | a few whole-request refusals have none | "fields may be added" | Yes | Nothing to do. |
| `message` and `detail` are reworded | sentences | "Output meant for people may be reworded at any time"; an error code "keeps its meaning. Its wording may improve." | The old words go. They are words for a person, and no key changes. | Release notes list each sentence, old beside new, under "what was fixed". A program that compared a `message` to exact text was reading words for a person; the notes say to read `rule`. |
| The page's sentences, button and heading | a page | words for a person | not applicable | Nothing: a person reads it. |
| `corvid act` prints one line per entry | a terminal's error line | output for people | not applicable | Nothing. |
| Entry `found` retires | text in three encodings | a removal: "at least two releases and at least six months" of warning | **Yes, for the whole period**: `found` keeps today's value beside `value` | Clients mark `found` deprecated. Notes carry it under "what breaks next" in every release of the period. |
| Keys beside the list retire: `path`, `expected`, `found`, `field`, `rule`, `message`, `parameter` | today's two sets | the same removal rule | **Yes, for the whole period**, with today's values, written by one function that is deleted at the end | The same. This is slice 3 of the earlier proposal, unchanged. |
| `error` becomes `invalid_input` where it is `invalid_body`, `invalid_form` or `invalid_query` | one of four codes | a change of meaning: "its own heading in the release notes, the old and new behaviour side by side, and a warning in the release before wherever the compiler can see the affected code"; approved by the owner in writing | **No.** One key holds one value. What can live beside it is the other thing to key on: the `refused` list, present on every refused input from slice 2. | Below. |

**Moving a caller off the old codes.** The one change that cannot be made side by side is prepared so that no careful caller is caught by it:

1. From slice 2, the documentation and the release notes say to key on `400` with a `refused` list, which is true before and after.
2. From slice 5, each generated client has a typed refused input and a test for it (`isRefusedInput(body)` in TypeScript, `CorvidRefusedInput` in Python, and the same in Swift and Kotlin) that reads the list and not the code. A caller on a regenerated client is moved without reading a note.
3. From slice 5, `corvid check` warns where a Corvid program compares text to `"invalid_body"`, `"invalid_form"` or `"invalid_query"`, which is where the compiler can see affected code: a test of a route's answer, or a connector calling another Corvid application. `corvid upgrade` rewrites those to `"invalid_input"` in the release that changes the code.
4. Every release of the period lists the three codes under "what breaks next".
5. The release that changes them has the heading the stability page requires, and before the owner approves it the change is run against every example, recipe and reference application here. A count by file name today: the three codes are named in about three test files each, one example (`invalid_query`), three pages of documentation and one page script (`invalid_form`). Each is to be read, not only counted, before slice 6; a script that reads the code is the lesson of an earlier change to a status.

What `corvid upgrade` cannot do is move a caller written in another language by hand. For that caller the answer is the period, the notes and the list.

## Native code

A built server answers the same bytes because it writes them with the same function. `corvid-public-json` is linked by the runtime already: a built server calls `action_input_refusals`, `calc_rule_answers` and `request_text` in it today. `Refused`, `RefusedInput` and the sentences live there and need nothing from the interpreter.

What each side keeps of its own is only what must differ: how a value is built and how a rule of the program's own is run. The interpreter runs a calc through `corvid_vm`; a built server runs its compiled entry (`ffi_bridge/rule_entries.rs`). Each hands back `Refused` values. Three things that are written twice today become one:

- **Reading a record from text.** `corvid-cli/src/request_text.rs` (`record_from_values`) and the built server's `route_runner_exports.rs` (`text_record`) are the same loop: read each field's text, hold it to its rule, collect refusals, stop at 50. The built server's version reads text into JSON first and decodes after. That version moves to `corvid-public-json` and the interpreter calls it, decoding the JSON through its own decoder as it does a body.
- **Which `error` an action's input answers with.** Written in `action_calls.rs` and again in `decoded_rules.rs`. It goes away: the writer has one code, and for the period one function gives the old code from the part of the request and the kind of input.
- **An action's several parameters.** `action_calls::json_input` and `text_input`, and `action_endpoint_exports` with its held `REFUSED` list, each assemble the body. Both hand their `Refused` values to the writer.

A field's label is in a built program already (`typed_json::plan_declared` gives each declared field with its label, and the built server calls `labelled_sentence` with it). The table of forms for (f) is written into the program as its rules are, registered when it starts.

One test holds it: a table of requests (each way of arriving, crossed with which rule refuses and which value is first) sent to `corvid serve` and to a built server, comparing the two answers byte for byte and each to the answer written in the test. It extends the tests that compare the two servers now (`serve_calc_rules.rs`, `native_route_calc_rules.rs`, `serve_refusals_in_words.rs`).

## Slices

Each is built for both servers in one piece of work and has the both-servers test above for its part.

1. **One writer, the same bytes.** `refused_input.rs` with `Refused` and `RefusedInput`; every builder in the table of (g) becomes a constructor or a call; `to_json` writes exactly today's answers. No test that holds a shape changes, which is the proof. The both-servers table is added, holding today's bytes. A refactor, in commits that move one builder each.
2. **The entry grows.** `in`, `label`, `value` and `missing` on every entry; a `refused` list on every refused input; the reading of a record from text shared. An addition. The backend guide's section is rewritten around the entry, and says what to key on.
3. **One sentence.** `Refused::message` words every refusal for every way of arriving; `detail` is made from the list; the page, `corvid act` and the failure page read entries and take no sentence apart; under a field the sentence stands alone. The release notes list each sentence, old beside new. Items 233 (the words under a field, `is not Decimal`) and 234 (`the out-of-range integer 8.0`) close here.
4. **The returned form's words.** The table of forms, the `corvid_form` field, the button and the heading. The page is checked in a browser for the three points of "Accessible by default": the sentence is tied to its field, focus lands on the first refused field, the heading is announced. Items 228 and 233 (the button) close here. *The button is built, on both servers: [a refused form keeps its button's words](a-refused-form-keeps-its-buttons-words.md). The heading and the browser check of the page are still to do.*
5. **The contract and the clients.** `RefusedInput::schema()` in OpenAPI and the application contract, for a route and an action; a typed refused input in each generated client; the warning in `corvid check`; the old keys and codes marked deprecated where a client shows them.
6. **The old shape retires.** `error` is `invalid_input`; `found` and the keys beside the list go; `corvid upgrade` rewrites the codes in Corvid source. **Not built until the owner approves it in writing here**, and not before the period the owner sets in answer to question 1.

Item 225 is ticked when slice 5 is on `main` for both servers, with a line saying slice 6 is scheduled and what it waits for.

## Out of scope

- The status of a refusal: `400` stays.
- Refusals that are not about a value: not signed in, not permitted, waiting for approval, not found. They keep `{"error", "detail"}`.
- An action that runs and returns an error of its own: [An action that fails says so in its status](an-action-that-fails-says-so-in-its-status.md).
- How a reply writes a choice: [A plain choice is its name in JSON](a-plain-choice-is-its-name-in-json.md).
- A date type and a range rule for `Decimal` (items 220 and 224). When they exist, each adds one row to the table in (d).
- `T.from_json`, a tool's answer and a model's answer. They refuse through the same decoder and will read better for slice 3's sentences, but what a program is handed there (`JsonError`) is a type of the language and is not changed here.
- Translating messages. `message` is the one place a translation would go, which is a reason for it to be one function.
- RFC 9457 as the envelope.

## Questions for the owner

1. **Which rule of the stability page governs the JSON a served application answers with, and so how long the old codes and keys stay?** The page names the language, the tools and stored data. Recommendation: say on that page that a served application's answers follow the tools' rule ("keeps its field names; fields may be added"), that removing a key or a code's value follows the removal rule (two releases and six months), and that 0.2.6's refusal shape is the first thing held to it. That puts slice 6 no earlier than two releases and six months after the release that ships slice 2. The other reading, that Corvid is before launch with almost no outside callers and the change should be made now, is the one 0.2.6 took and its notes apologised for.
2. **Approve slice 6**: one `error` code, and the retirement of `found` and of the keys beside the list. A change of meaning, so the owner's in writing. Recommendation: approve it in principle now, so slices 1 to 5 are built toward a settled end, with the date set by the answer to question 1 and the run against this repository's programs attached before it is built. If the answer is no, slices 1 to 5 still stand on their own, and the fallback for the code is the second alternative above: stop the flip only.
3. **RFC 9457.** Adopting it would need a published, stable address for each `type`, which is publishing outside the repository. Recommendation: not now, for the reasons above; keep the door open as described.
