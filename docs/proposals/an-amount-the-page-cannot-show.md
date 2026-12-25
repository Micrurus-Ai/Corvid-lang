# An amount the page cannot show

Readiness item 227, from a tester of 0.2.6, with item 220's "no built-in rule holds a `Decimal` to a range".

## What happened

An invoice tracker took an amount of `1.005` through its form and stored it. From then on the page that lists invoices answered `500` to everyone, because it calls `amount.format_currency("USD", "en-US")`, and formatting never rounds: an amount with more digits than the currency shows traps. That is documented. Nothing warned before it happened, and one person's value took the page down for all of them.

Two things were missing. The program had no way to say "an amount has at most two places" at the door, short of a calc of its own. And the compiler, which can see a `Decimal` of unknown precision reach `format_currency`, said nothing.

## The design

### 1. Two built-in rules for a `Decimal`

```corvid
type NewInvoice:
    customer: String where len_between(1, 80)
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
```

- `between(low, high)` holds a `Decimal` to a range, as it holds an `Int`. The bounds are decimal literals, compared exactly.
- `at_most_places(n)` refuses a value with more than `n` digits after the point. `12.5` passes `at_most_places(2)`; `1.005` does not. Trailing zeros count as written: `1.500` has three places, because a `Decimal` keeps its scale and prints it.

They join with `and`, in either order, as a length and `not_blank` do.

A built-in rule, so it is checked everywhere a rule is, from the one declaration:

- **Interface.** The form's field carries a `pattern` that allows at most `n` digits after the point, so the browser stops `1.005` before it is sent, and the refused form says "Amount must have at most 2 decimal places."
- **Backend.** A JSON body, a query value, a form and a table column are all refused the same value in the same words. A table column with the rule cannot hold `1.005`, whoever writes it.
- **AI.** An assistant's tool schema carries the same pattern and bounds, so a model's call with `1.005` is refused with the rule's sentence, which it can read and correct.

### 2. The compiler follows how many places an amount can have

For every `Decimal` expression the checker keeps one fact: the most places it can have, or "not known".

| Expression | Places |
| --- | --- |
| A literal `19.90` | as written: 2 |
| A field or parameter with `at_most_places(n)` | `n` |
| `x.round_half_even(n)` and the other rounding methods | `n` |
| `a + b`, `a - b` | the larger of the two |
| `a * b` | the two added |
| A table's `sum` or `sum_by` of a column with `at_most_places(n)` | at most `n` |
| A table's `min` or `max` of such a column | at most `n` |
| `a if c else b`, a `match` that gives amounts | what any arm can have |
| A name a pattern opens out of an `Option` or `Result` (`Some(x) -> ...`), or `x?` | what is inside |
| Anything else: a field with no rule, a column with no rule, text parsed at run time | not known |

Where a `Decimal` reaches `format_currency` with a currency the compiler can read:

- **Known to fit** (at most the currency's minor digits): nothing is said.
- **Known not to fit** (`price * 1.0825` with two and four places into `"USD"`): a compile error. It would trap on every call. The message shows the fix: `.round_half_even(2)`, or `currency.minor_digits()` for a currency chosen at run time.
- **Not known**: a warning at the call, naming the value that is not bounded and both fixes: round here, or put `at_most_places` on the field it came from. A warning and not an error, because a program that stores only what it rounded is correct and the compiler cannot always see that.

A currency chosen at run time has minor digits the compiler cannot read. There the warning is given unless the amount was rounded to `currency.minor_digits()` of that same value.

### How native code holds the same rules

Agreed with the session that owns native code, before anything is built:

- Native code checks a built-in rule wherever it builds a record, assigns a field, starts a call with a ruled parameter or writes a table row. Today that check knows `between` on an `Int`, a length and `not_blank`, and passes over any other pair of rule and type without a word. A `Decimal` rule added only to the checker and the interpreter would compile natively and never be checked there: a built program would store `1.005` where `corvid run` refuses it. So the native check gains its `Decimal` arm in the same pull request as each rule, and the pass-over becomes a refusal to build that names the rule and the type, so no later rule can slip through the same way.
- A range on a `Decimal` has decimal bounds. They are their own form in the compiled program, not the integer bounds an `Int`'s range carries, so neither can be taken for the other.
- Places are counted as written, so native code must keep an amount's scale in the text it holds. A test builds a program in which `1.500` is refused by `at_most_places(2)`.
- What arrives from outside (a JSON body, a form, a query, `from_json`) is checked by the one function both engines already share, on the amount's exact text.

### What does not change

`format_currency` still never rounds and still traps on an amount it cannot show. Rounding money is a decision with a direction, and it belongs in the source.

## Alternatives

- **Show the extra digits** (`$1.005`). No trap and nothing rounded, so the page stays up. But a receipt that shows a tenth of a cent is a wrong document that looks right, and the stored value is still wrong for every sum and export after it. The value should not have been accepted; this would hide that it was.
- **`format_currency` returns a `Result`.** Every caller then handles a failure that correct programs never have, and every existing program stops compiling.
- **Round on the way in, silently.** A form that turns `1.005` into `1.01` has changed what the person typed without telling them. Refused.
- **A rule named `places(2)`.** Reads as "exactly two", and `12.5` typed into a form is a fine amount. `at_most_places` says what it checks.
- **A money type** (`Money("USD")`) that carries its currency and places. It may be right later, for sums across currencies. It is a type with arithmetic and storage of its own; the two rules close this hole with what exists.

## Stability

Two new built-in rule forms; no existing program changes meaning. A program that formats an amount known not to fit stops compiling, and it trapped on every such call before. A new warning appears on programs that format an unbounded amount: listed in the release notes under what a correct program now hears.

## Slices

1. `between` on a `Decimal`: the rule, the checker, both engines, the form field's range, the schema, and the both-servers test. A value at each bound and one past each. *Built on both engines (#1066). Two things differ from the sentence above, because an amount is sent and typed as text: the form's field gets no `min` or `max` (they apply to a number control, and a `Decimal` is a text field with the decimal pattern), so the browser checks the shape and the server the range; and a schema carries the bounds as exact text beside the pattern (`x-corvid-minimum`, `x-corvid-maximum`, and the range in the description), never as a numeric `minimum`, which would round. `record.amount += x` on a `Decimal` field runs on both engines too (#1067).*
2. `at_most_places(n)`, joined with `between` by `and`: the same places, with the pattern on the form field and in the schema. The both-engines test stores through a table column with the rule. *Built on both engines. `n` is a whole number from 0 to 28, the most places a `Decimal` holds, and any other is a compile error. Three things differ from the sentences above. The refused form says what to write, in the one-sentence style every refusal now has, with no field name: "Write an amount with at most 2 decimal places."; the list at the top of the page puts the label in front. A range joined to the places is one rule with them, so a value that breaks either, or both, is told the one sentence that says both: "Write a number between 0.01 and 100000 with at most 2 decimal places." And the schema carries the places three ways: the anchored `pattern` the form's field carries (`^[+\-]?[0-9]+(\.[0-9]{1,2})?$`), which a JSON Schema validator checks; the number, under `x-corvid-max-decimal-places`; and the rule in words in the description. The range beside it stays exact text under `x-corvid-minimum` and `x-corvid-maximum`, as slice 1 left it. A form drawn for an action's own parameters, as opposed to its input record, carries no rule of any kind to the browser yet, this one included; the server refuses the value either way.*
3. The places fact in the checker; the compile error for an amount known not to fit; the warning for one not known. Tests for each row of the table above, and for a currency chosen at run time. *Built: the error is `E0519` and the warning `W0501`. The checker keeps two numbers for each amount, the fewest places it can have and the most, because "known not to fit" needs the fewest (a field with `at_most_places(2)` may hold `5`, so on its own it is never known not to fit) and "known to fit" needs the most. `a + b` takes the larger of each, `a * b` adds each up to the 28 places a `Decimal` holds, which is what `corvid_decimal` does on both engines. Decided here, where the table left it open: a local has what every value written to it can have, wherever the write is in the source, so a write later in a loop counts; a local written from itself, `total = total + row.amount`, is worked out by widening from "nothing yet" until the answer stops changing, so a running total of ruled amounts is known to fit. A loop's variable and a value bound by a pattern are not followed. A whole number (`Int`) in a sum has no places. With a currency chosen at run time an amount with no places also fits, as it fits every currency, and a currency or a place count written once in the source and read through a name (`euro: Currency = "EUR"`, `places = euro.minor_digits()`) counts as written. The currency the rounding names must be the same value as the one formatted: a local written once, or a field of one; a local written again may name another currency by then, so it gets the warning. The error points at the amount and names it when it is a name or a field (`i.amount`), and says "this amount" otherwise. The check runs in the compiler, so every command and both engines give it; a test runs each fix the messages name on the interpreter and as a built binary.* *Widened after, so a correct program is not warned about: a table's `sum` and `sum_by` of a ruled column have at most the column's places and none at the fewest (no rows give zero), and its `min` and `max` the column's own; a choice between amounts, `a if c else b` or a `match`, has the fewest of its arms' fewest and the most of their most, so a choice between two and three places is a warning and one between two amounts of four is an error; `Some(x)` and `Ok(x)` hold what `x` has, `None` and `Err` hold no amount, and a `Decimal` name a pattern opens out of an `Option` or a `Result`, or `x?`, has what is inside. An `Option` or a `Result` in a local is followed as a `Decimal` local is, since neither changes once made. An item read from a list or a map is followed only when the list or map is made where it is read, as `sum_by(...)[key]` is: one held in a local is a shared cell that can change in place, through `append` or another name for it, so a read from it stays not known.*
4. The reference page on `Decimal`, the field-rules page and the forms chapter; the invoice example in `examples/` gains the rule, so the gallery shows it. *In part with slice 3: the `Decimal` reference page says what the compiler checks, and the expense tracker, the example this item came from, puts `at_most_places(2)` on its amount, its gallery test refusing `1.005`. The field-rules page and the forms chapter are still to come.*

## Out of scope

Stopping one row's failure from failing a whole page. A page that formats a list fails as a whole today when one item traps; whether a list view should isolate an item's failure is a separate question about pages, filed as item 235 of the readiness list.
