# Rules a field can carry

## What a person reads

Write `shown as` after the type and before any `where` rule.

```corvid
type Expense:
    value_eur: Decimal shown as "Value (€)"
    note: String shown as "What it was for" where not_blank
    paid_by: String
```

`form_for` uses the label on a blank form, a filled form and a form sent back for correction. A refusal names the field by that label. An assistant sees it as the field's `title` in the action's input schema; the field's `description` still says its rule in words, as it does for a field without a label, so a field written `amount: Decimal shown as "Amount" where between(0.01, 100000)` is published with `"title": "Amount"` and a description ending `a number between 0.01 and 100000`. A label on a field with no rule is a title alone. The name in code and the JSON key stay the same. A separate `@json(key: "...")` still controls the JSON key ([below](#what-a-request-calls-a-field)).

The quoted label must contain more than spaces. Without a label, the form turns `paid_by` into “Paid by”.

## What a request calls a field

A field is sent under its name. When the sender uses another name, give it with `@json(key: "...")`:

```corvid
type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank

action add_comment(new: NewComment) -> String requires anyone:
    return new.name
```

The name in the quotes is the field's key. It is what a JSON body, a form and a query string call the field, on `corvid serve` and on a built server, what OpenAPI publishes, and what the generated TypeScript and Python clients send. `form_for`, `button_for` and `address_for` send it. Your code uses the field's name, `new.captcha`. `@json(case: camel)` before a `type` gives every field of it such a key (`reply_to` is `replyTo`); `pascal` and `kebab` do the same.

This is how a form with a captcha is read: the captcha adds a field with a name of its own to the page's form, such as `cf-turnstile-response` or `g-recaptcha-response`. Write that form by hand, as `form_for` would draw a second control with the same name.

- **A refusal** calls the field its key in `path`, written as for a JSON body: `replyTo`, and `["cf-turnstile-response"]` for a key that is not a plain name. Its `label` is the field's `shown as`, or is made from the field's name: `Captcha`.
- **The field's name is read too**, in a form and a query, so a page or a link written before the key was read keeps working. A form that sends both is refused with "Give one value here." A JSON body is read by the key alone.
- **A key cannot be** `corvid_csrf`, `corvid_form` or `corvid_back` on a record that a form sends: a form keeps those names for itself.
- **A segment of a route's path, a parameter of an action and a flag of `corvid act`** have no key: each is its own name.

## Which values a field accepts

A field can say which values it accepts, after its type, with `where`.
This page lists every rule there is. The
[types chapter](../book/05-types.md#field-refinements) explains them with
longer examples.

```corvid
calc web_address(s: String) -> Bool:
    return s.starts_with("https://")

type NewItem:
    name: String where len_between(1, 80) and not_blank
    copies: Int where between(1, 99)
    price: Decimal where between(0.01, 100000)
    tags: List<String> where len_between(0, 5)
    note: String where not_blank
    link: String where web_address else "Start the link with https://"

agent item(name: String, copies: Int, price: Decimal, tags: List<String>, note: String, link: String) -> NewItem:
    return NewItem(name, copies, price, tags, note, link)
```

## The rules

| Rule | Goes on | Accepts |
| --- | --- | --- |
| `between(min, max)` | `Int` | a number from `min` to `max`, both included |
| `between(min, max)` | `Decimal` | an amount from `min` to `max`, both included, compared exactly; each bound is written in digits, with or without a point |
| `len_between(min, max)` | `String` | text of `min` to `max` characters, both included; a space is a character |
| `len_between(min, max)` | `List` | a list of `min` to `max` items, both included |
| `not_blank` | `String` | text with at least one character that is not white space |
| `len_between(min, max) and not_blank` | `String` | both of the two rules above, joined with `and` in either order |
| `at_most_places(n)` | `Decimal` | an amount written with no more than `n` digits after the point; `n` is a whole number from 0 to 28 |
| `between(min, max) and at_most_places(n)` | `Decimal` | an amount inside the range and with no more than `n` places, joined with `and` in either order |
| a `calc` of your own, by name | the type the calc takes | a value the calc returns `true` for |

Each built-in rule also goes on an `Option` of the type it goes on, and
holds the value when there is one ([below](#a-rule-on-an-optional-field)).

A length with `not_blank`, and a range with `at_most_places`, are the
two pairs of rules that can be joined with `and`. Any other pair is a
compile error.

A rule on a field of the wrong type is a compile error: `between` on a
`Float`, for example, is refused and the message names the types each
rule goes on.

### A rule on an optional field

Every built-in rule goes on an `Option` of the type it goes on, written
the same way:

```corvid-fragment
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    tip: Option<Decimal> where between(0, 100) and at_most_places(2)
```

The rule holds the value when there is one, and `None` always passes:
`note` may be left out, and when it is given it has 1 to 80 characters.
`Some("")` is refused with the rule's own sentence, "Write text of 1 to
80 characters.", or with your words after `else`. This holds on a
record's field, a parameter and a table's column, everywhere a rule is
checked (below), on `corvid run` and in a native build. A form draws the
field without `required` and with the rule's `minlength`, `min`, `max`
or `pattern`, which a browser checks only when the field holds
something; the field left empty is `None`. A schema publishes the field
as one that may be `null` or left out, with the rule's bounds beside it.
A page that edits a record in place (`browser state`) holds the same
field: its control is not `required`, empty is `None`, and a value the
rule refuses is told the same sentence the posted form says, on
`corvid serve` and on a built server.

One `Option` is opened, never two: a rule on `Option<Option<String>>`
is a compile error. A calc of your own is given the whole value, the
`Option` included, so it takes `Option<String>` and says what `None`
means; a calc that takes a `String` on an `Option<String>` field is a
compile error that says so.

### A range on a `Decimal`

```corvid-fragment
    price: Decimal where between(0.01, 100000)
```

The bounds are read from their digits and the value is compared with
them exactly, never through a `Float`: `0.01` is accepted and `0.009` is
not; `100000.00` is the number `100000` and is accepted, and `100000.01`
is not. A whole bound is a decimal too, so `between(0, 50)` on a
`Decimal` accepts `50.00` and refuses `50.01`. A refusal shows each
bound as you wrote it: "Write a number between 0.01 and 100000." A
bound with a decimal point on an `Int` is a compile error, and so is a
bound a `Decimal` cannot hold exactly, such as `1e3`. A range does not
limit how many digits follow the point: `0.015` is inside
`between(0.01, 100000)`. `at_most_places` does.

### How many places a `Decimal` has

```corvid-fragment
    price: Decimal where between(0.01, 100000) and at_most_places(2)
    units: Decimal where at_most_places(0)
```

`at_most_places(n)` refuses an amount written with more than `n` digits
after the point. Places are counted as written, because a `Decimal`
keeps the digits it was written with and prints them: `12`, `12.5` and
`1.50` pass `at_most_places(2)`; `1.005` does not, and neither does
`1.500`, which is the number `1.5` written with three places.
`at_most_places(0)` accepts `7` and refuses `7.0`. A value your code
computes has the places its arithmetic gives it: `10.00 * 1.5` is
`15.000`, so round it before it goes into the field,
`(price * rate).round_half_even(2)`.

`n` is a whole number from 0 to 28, the most places a `Decimal` holds;
any other number is a compile error. On an `Int`, or on any type that
is not a `Decimal`, the rule is a compile error that says so.

Joined to a range, both hold, and a refused value is told both in one
sentence, whichever it broke: "Write a number between 0.01 and 100000
with at most 2 decimal places." Alone, the sentence is "Write an amount
with at most 2 decimal places.", or "Write an amount with no decimal
places." for `at_most_places(0)`.

This is the rule to put on an amount that is shown with
`format_currency`, which never rounds and stops the program on an
amount with more places than the currency has: with
`at_most_places(2)` on the field, `1.005` is refused where it arrives
and never reaches the page.

### Your own words for a built-in rule

After any built-in rule, joined or not, `else` and a text give the words
a person is told when the rule refuses their value, in place of the
rule's own sentence:

```corvid-fragment
    quantity: Int where between(1, 99) else "Order between 1 and 99"
    name: String where len_between(1, 80) and not_blank else "Give your name"
    total: Decimal where between(0.01, 100000) and at_most_places(2) else "Write an amount to the cent"
```

A refused `quantity` is told "Order between 1 and 99" wherever it is
refused: under the field on a form and in the list at the top of it, as
the entry's `message` in a refused request, in a refused `from_json`,
to a model whose answer is refused, and in the error that stops a run
when your own code builds the value, which then reads
"`` `Order.quantity`: Order between 1 and 99 (this value is 100, which
`between(1, 99)` refuses) ``". The words change only what is said: the
rule accepts and refuses the same values, the entry's `rule` still names
it, and a published schema keeps its `minimum`, `pattern` and other keys,
with your words as the field's description. An empty text, or one of only
spaces, is a compile error: write the words, or leave out `else` and the
rule's own sentence is told.

## A rule of your own

Name a `calc` that takes the value and returns `Bool`. After `else`,
write what a person is told when their value is refused:

```corvid-fragment
    link: String where web_address else "Start the link with https://"
```

A person whose value is refused is told those words and nothing else.
Without `else` they are told "This value is not accepted.", so write the
`else`: only you know what the rule wants. The calc's name is never
shown to a person; a refusal's entry carries it in `rule`, for you and
for a log. (A value your own code builds that breaks the rule stops the
run with an error that names the field and the rule: "`NewItem.link`
must satisfy `web_address`".) For now the calc must be declared in the same module as
the type; a calc imported from another module is refused, and the
message says to declare one here that calls it.

## Where a rule can be written

- **A record's field**: every rule.
- **A table's column**: `between`, `len_between`, `not_blank` and
  `at_most_places`, written the same way. A calc of your own on a column is refused for
  now, and the message says so: a table's row cannot run one yet. Put
  it on the record a form or an action takes, and make the row from
  that record:

  ```corvid-fragment
  type NewRecipe:
      batch_cost: Decimal where money_amount else "Write a cost with at most two decimal places"

  table Recipe:
      key id: Int numbered
      batch_cost: Decimal
  ```
- **A parameter** of an agent, a tool or an action: `between`,
  `len_between`, `not_blank` and `at_most_places`. A calc of your own on a parameter is
  refused for now, and the message says so; put it on a record's field
  and take the record.

## Where a rule is checked

A rule holds for every value of the field, wherever the value comes
from: built in your code, a JSON body, a form, a query string, an
action's input, a model's answer and an assistant's call. A constant in
the source that breaks a rule is a compile error. A form generated for
the type carries an `Int`'s range, a text's lengths and `not_blank` to
the browser, which checks before sending; the server checks either way.
The table below says what each rule gives its control. A `Decimal` is
typed into a text field, so that what is typed is never rewritten; the
browser checks that it has the shape of a decimal number, with no more
digits after the point than `at_most_places` allows, and the server
checks its range. A rule of your own that refuses empty text makes its
field required in the browser; the rest of what it refuses is checked by
the server. When the browser refuses a value, it says the sentence the
server's refusal says for the same text (the rule's sentence, your words
after `else`, or for text that is not a number at all, "Write a whole
number."), set by the page's forms script, on `corvid serve` and on a
built server.

| Rule | What the field's control carries | What the browser checks before sending |
| --- | --- | --- |
| `between(min, max)` on an `Int` | `min` and `max` | the range |
| `between(min, max)` on a `Decimal` | nothing for the range | only that it is an amount; the server checks the range |
| `at_most_places(n)` | a `pattern` with no more than `n` digits after the point | the places |
| `len_between(min, max)` on a `String` | `required` and `minlength` when `min` is 1 or more, and a `pattern` that holds both lengths | both lengths |
| `not_blank` | `required`, `minlength="1"` and a `pattern` that needs a character that is not white space | that it is not blank |
| `len_between(min, max) and not_blank` | the two rows above, in one `pattern` | both lengths and that it is not blank |
| a `calc` of your own | `required` when it refuses empty text | only that |

A text's length is counted in characters, in the browser as on the
server: `Ada` is three, and one emoji is one. The control does not carry
HTML's `maxlength`. That attribute counts in UTF-16 units, two for an
emoji, so `maxlength="20"` on `len_between(2, 20)` would stop a person at
ten emoji that the server accepts; it also cuts a paste short without
saying so. The `pattern` counts characters as the server does and refuses
the whole text in the rule's sentence, "Write text of 2 to 20
characters.", so nothing typed or pasted is cut and nothing the server
accepts is refused.

A text that allows more than 100 characters is a box of several lines,
and HTML gives such a box no `pattern`. The box carries the same pattern
in `data-corvid-pattern`, and the page's forms script checks it, counting
each line end as the two characters a form sends for it, which is how
the server counts it. Without the script the browser checks the box's
`required` and `minlength` only, and the server refuses the rest.

### The amount a refusal shows

Text that is no amount is told to write one, with an example: "Write an
amount such as 12.50." On a field held to a rule the example is an
amount that rule accepts, in the form before anything is sent and in the
server's refusal alike:

| Field | It is told |
| --- | --- |
| `price: Decimal` | Write an amount such as 12.50. |
| `tip: Decimal where at_most_places(1)` | Write an amount such as 12.5. |
| `units: Decimal where at_most_places(0)` | Write an amount such as 12. |
| `fee: Decimal where between(100, 200)` | Write an amount such as 100. |
| `share: Decimal where between(0, 1)` | Write an amount such as 0.50. |
| a `Decimal` held to a `calc` of your own | Write an amount in digits, with a point before any decimals. |

The example is the first of `12.50`, `1.50` and `0.50`, written with no
more places than the rule allows, that the rule accepts; then one of the
range's own bounds. A rule of your own has to be run to know what it
accepts, so its field is shown no example, and neither is a field whose
range and places no amount can meet. An argument given on the command
line to `corvid run`, or to a built program, is not read with its
parameter's rule in hand yet and is still shown `12.50`.

An optional field left empty on a form, or sent as empty text in a
query, is `None`, as a field left out is; in a JSON body, `null` and a
field left out are `None`, and `""` is text.

Text a request brings is refused if it holds a NUL character, the
character with the number 0, whatever rule its field has: PostgreSQL
cannot store it, and nobody can see it. Text already stored is still read.

A refused value from a request is answered `400`. Its `refused` list
names every value a rule refused, each where it sits in what was sent
(`link`, `orders[1].sku`) and in which part of the request (`query` or
`body`), with the rule's message, and says whether nothing was sent
there (`missing`). It carries what was sent as `value`, as JSON,
unless the value is or can hold a `Secret`, is longer than 200
characters, or holds a number too large for a 64-bit float (`1e400`),
which a JSON reader such as serde_json cannot read; `found` then names
the number as it was sent. A number is written exactly as it was sent: `1e-500`
stays `1e-500` and `18446744073709551617` stays whole, never the
nearest 64-bit float. It names the field as the form does, in `label`: the
field's `shown as`, or the label made from its name. A form a person
posted comes back with each of those messages beside its field. The
[backend guide](../guides/backend.md) shows the whole answer.

A rule on an action's own parameter is answered the same way. With
`action tip(copies: Int where between(1, 9), note: String)`, a call
that sends `{"copies": 30, "note": "x"}` is answered `400`, the action
does not run, and the entry is the one a record's field of that name
and rule gets:

```json
{"path": "copies", "in": "body", "label": "Copies", "rule": "between(1, 9)",
 "message": "Write a number between 1 and 9.", "found": "30", "value": 30, "missing": false}
```

The same holds for a form, for `corvid act` and for an assistant's
call, which is told the entry as a tool error it can correct. A
parameter has no `shown as`, so its label is made from its name.

A published schema (OpenAPI, and the input schema an assistant reads)
carries an `Int`'s range as `minimum` and `maximum`. A `Decimal` travels
as a string, which those two do not apply to, so its range is published
as each bound's exact text, under `x-corvid-minimum` and
`x-corvid-maximum`, and in the field's description in words ("a number
between 0.01 and 100000"). The server checks the range.

A `Decimal`'s places are part of the shape of its text, so a schema can
say them exactly. With `at_most_places(2)` the field's `pattern` is
`^[+\-]?[0-9]+(\.[0-9]{1,2})?$`, the pattern the form's field carries,
which a JSON Schema validator checks; the number is published under
`x-corvid-max-decimal-places` too, and the description says the rule in
words ("a number between 0.01 and 100000 with at most 2 decimal
places"). The application contract carries the same as
`max_decimal_places` and `pattern`. A built-in rule with your own words
after `else` has them as its description in the schema, on a field of
any type, and as `rule_message` in the application contract.

## Ask a rule before storing

A value your own code builds is held to its field's rule where the
record is built, and a value that breaks it stops the run: the line
that built it is at fault. On a server the caller is answered `500`,
and the log names the field. That is right for a value the program
computed wrongly. For a value a person sent and the program tidied,
ask the rule first and answer them:

```corvid
database people:
    engine: sqlite
    location: "people.sqlite"

table Person:
    key id: Int numbered
    name: String where len_between(2, 60)

action add_person(name: String where not_blank) -> Result<Person, Refused> requires anyone:
    tidy = Person.name.check(name.trim().to_upper())?
    return Ok(Person.add(tidy))
```

`Type.field.check(value)` is `Result<T, Refused>`, where `T` is the
field's type. It asks the rule the field declares: a built-in rule,
joined or not, or a calc of your own, on a record's field or a table's
column. It is `Ok(value)` when the rule takes the value and
`Err(refused)` when it does not. It stores nothing and has no effect.

`Refused` is a built-in record of four fields, all `String`:

| Field | Holds | For `" a "` sent to the action above |
| --- | --- | --- |
| `field` | the field's name | `name` |
| `rule` | the rule as written | `len_between(2, 60)` |
| `message` | the sentence a refused input of that rule is told, or your words after `else` | `Write text of 2 to 60 characters.` |
| `found` | the value as a refusal shows it: JSON for text and numbers, and a list by its length | `"A"` |

An action, or a route that answers `json`, whose error is `Refused`
answers a returned one as a refused input is answered: `400`, and the
entry a refused parameter gets. When it returns `Ok(person)` it answers
`200` with `{"tag": "ok", "ok": {...}}`, as every `Result` does. An action
that answered the plain record before has changed its answer, so change
its callers with it.

```json
{
  "error": "invalid_input",
  "detail": "`name`: Write text of 2 to 60 characters.",
  "path": "name",
  "rule": "len_between(2, 60)",
  "message": "Write text of 2 to 60 characters.",
  "refused": [
    {"path": "name", "in": "body", "label": "Name", "rule": "len_between(2, 60)",
     "message": "Write text of 2 to 60 characters.", "found": "\"A\"", "value": "A", "missing": false}
  ]
}
```

- A program that sends JSON reads the shape it already reads for its
  own input. The generated TypeScript and Python clients throw it, with
  each entry in [`error.refused`](../book/12-errors.md#a-route-or-an-action-that-returns-an-error).
- A form a person posted is drawn again, holding what they typed, with
  the sentence beside the field named `name`. When the form has no
  field of that name, the sentence is said in the list at the top.
- An assistant's call is told the entry as a tool error it can correct.

To refuse several fields in one answer, return `Result<T, List<Refused>>`:
each refusal is one entry, in the list's order. `in` is `body` for an
action, and for a route the part its input arrives in.

The entry names the field as the request's own input does. When the
record the caller sent has a field of the same name, the entry's `path`
is that field's JSON key and its `label` is that field's label, so a
form says "Book title" beside the control called "Book title", even
when the rule asked is another type's. When it has none, `path` is the
name of the field whose rule was asked, and `label` is made from it.

The `error` code for an action is `invalid_input`, however the input was
sent. An action that takes one record answers its own refused input
`invalid_body` for JSON when its type or a built-in rule refuses, and
`invalid_form` for a form, so a client that reads the code expects
either. [The codes, one by one](../guides/backend.md) are in the
backend guide. A route's code is the one its own refused
input has.

A value nobody asked about still stops the request, with `500` and
nothing stored. The server's log says which rule to ask:

```console
corvid serve: POST /actions/add_person failed (handler_failed): `Person.name`: Write text of 2 to 60 characters (this value is "A", which `len_between(2, 60)` refuses); to answer the caller instead, ask the rule first: `Person.name.check(...)`
```

`check` runs alike on the interpreter (`corvid run`, `corvid serve`,
`corvid test`) and in a native build (`corvid build`, and a built server
from `corvid build --target=server`): the same answer, the same `400`
body, the same form drawn again, and the same sentence in the log, which
a built server writes as the `error` of its JSON failure line.

What is refused when you compile:

- a field that declares no rule: there is nothing to ask;
- a field that holds a `Secret`: a refusal shows the value it refused,
  and a secret is never shown;
- a value that is not of the field's type.

Only `check` makes a `Refused`: it has no constructor and is not read
from JSON. A program that already declares its own type named `Refused`
keeps it, and is told where it calls `check` that the call returns the
built-in one.

A published OpenAPI document describes the `400` of such an action with
the schema a refused input has, and its `200` as the `Ok` case alone. A
generated client is given no status to read a typed `Err` from: it
meets the `400` as it meets a refused input.

## What is not built yet

- A native build (`corvid build`) checks `between` (on an `Int` and a
  `Decimal`), `len_between`, `not_blank` and `at_most_places`, with the same sentence as `corvid run`. It runs a calc
  of your own where a value is built or a field assigned, and a built
  server (`corvid build --target=server`) runs it on a route's query,
  form and body and on an action's input, with the same sentence and
  the same answer as `corvid serve`.
- A table's row runs no calc rule yet, on the interpreter or in a
  native build, so `corvid check` refuses a calc of your own on a
  column and says where to put it. The built-in rules work on a column.
- `T.from_json`, a tool's answer, a model's answer and a job's argument
  run no calc rule yet, on the interpreter or in a native build: every
  value of a field with a calc rule is refused there when the program
  runs, the same way on both, even a value the rule accepts.
- A calc of your own is still being built place by place. The
  [types chapter](../book/05-types.md#a-calc-as-the-rule) lists where a
  value held by one cannot go yet. Where it cannot, the program is
  refused with a message; a rule is never skipped.
