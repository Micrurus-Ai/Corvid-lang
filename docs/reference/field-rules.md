# Rules a field can carry

## What a person reads

Write `shown as` after the type and before any `where` rule.

```corvid
type Expense:
    value_eur: Decimal shown as "Value (€)"
    note: String shown as "What it was for" where not_blank
    paid_by: String
```

`form_for` uses the label on a blank form, a filled form and a form sent back for correction. A refusal names the field by that label. An assistant sees it as the field description in the action's input schema. The name in code and the JSON key stay the same. A separate `@json(key: "...")` still controls the JSON key.

The quoted label must contain more than spaces. Without a label, the form turns `paid_by` into “Paid by”.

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
| `len_between(min, max) and not_blank` | `String` | both of the two rules above; the one pair that can be joined with `and` |
| a `calc` of your own, by name | the type the calc takes | a value the calc returns `true` for |

A rule on a field of the wrong type is a compile error: `between` on a
`Float`, for example, is refused and the message names the types each
rule goes on.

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
`between(0.01, 100000)`.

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
message says to declare one here that calls it. `else` after
`not_blank` is refused: the built-in rule says what it refused in its
own words.

## Where a rule can be written

- **A record's field**: every rule.
- **A table's column**: `between`, `len_between` and `not_blank`,
  written the same way. A calc of your own on a column is refused for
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
  `len_between` and `not_blank`. A calc of your own on a parameter is
  refused for now, and the message says so; put it on a record's field
  and take the record.

## Where a rule is checked

A rule holds for every value of the field, wherever the value comes
from: built in your code, a JSON body, a form, a query string, an
action's input, a model's answer and an assistant's call. A constant in
the source that breaks a rule is a compile error. A form generated for
the type carries an `Int`'s range, a text's smallest length and
`not_blank` to the browser, which checks before sending; the server
checks either way. A `Decimal` is typed into a text field, so that what
is typed is never rewritten; the browser checks that it has the shape of
a decimal number, and the server checks its range. A text's greatest
length is checked by the server only. In a box of several lines, which a text that allows more than 100
characters gets, the browser refuses empty text for `not_blank` and the
server refuses text that is only white space. A rule of your own that
refuses empty text makes its field required in the browser; the rest of
what it refuses is checked by the server.

A refused value from a request is answered `400`. Its `refused` list
names every value a rule refused, each where it sits in what was sent
(`link`, `orders[1].sku`) and in which part of the request (`query` or
`body`), with the rule's message, and says whether nothing was sent
there (`missing`). It carries what was sent as `value`, as JSON,
unless the value is or can hold a `Secret` or is longer than 200
characters. It names the field as the form does, in `label`: the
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

## What is not built yet

- A native build (`corvid build`) checks `between` (on an `Int` and a
  `Decimal`), `len_between` and `not_blank`, with the same sentence as `corvid run`. It runs a calc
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
