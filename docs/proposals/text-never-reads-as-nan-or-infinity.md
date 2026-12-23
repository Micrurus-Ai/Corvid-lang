# Text never reads as NaN or an infinity

Status: proposed and built 2026-12-23 (#1223), on both engines. Readiness item 243. It changes what a correct program reads, so under [What may change](../stability.md) it needed the owner's written approval: the owner approved it on 2026-12-23, to ship in 0.2.7 without a warning release, and decided that a leading `+` is a number's sign everywhere a `Float` is read from text (see [A leading `+`](#a-leading-)). It also decides the case [a `Float` too small to hold is refused](a-float-too-small-to-hold-is-refused.md) left to this item: a program's own `"1e-500".parse_float()`.

## The problem

```corvid
traces: none

type Parcel:
    label: String
    weight: String    # the column as the spreadsheet export holds it

action quote(parcel: Parcel) -> Result<Float, String> requires anyone:
    kilos = parcel.weight.parse_float()?
    if kilos > 30.0:
        return Err("Too heavy to ship: send it as freight.")
    return Ok(kilos * 4.5)
```

`parse_float` reads text as Rust reads a 64-bit float. So, on `corvid run`, `corvid serve` and a built program alike:

| `weight` | Read as | What the action does |
| --- | --- | --- |
| `nan`, `NaN`, `-nan` | NaN | `kilos > 30.0` is false, as every comparison with NaN is, so the weight check passes. The quote is NaN, and writing the answer as JSON then fails ("the Float NaN has no JSON form"), far from the line that read it. |
| `inf`, `Infinity`, `+INF` | infinity | refused as too heavy, by luck of the comparison's direction; `kilos < 0.5` would have passed it |
| `-inf` | minus infinity | passes the check; the quote is minus infinity |
| `1e400` | infinity | as `inf` |
| `1e-500` | `0.0` | a parcel that weighs something is quoted at nothing |

Every other place Corvid reads a `Float` from outside text already refuses all five. A query, a form, a path and a flag of `corvid act` read through `corvid_public_json::number_text::float`, which calls `nan` and `inf` not a number, `1e400` too large and `1e-500` too near zero. A JSON body cannot carry NaN or an infinity at all. A literal in source past the largest `Float` is a compile error. `parse_float` is the one door left open, and it is the door a program uses for text it holds: a column of a file, an environment variable, a field declared `String`, a part of a model's text answer.

## The design

**`parse_float` reads through `number_text::float`, the function every other reading of request text into a `Float` already uses.** Then text never becomes NaN, an infinity, or zero from a number that is not zero, in any place Corvid reads a `Float`, and the rule lives in one function.

`parse_float(text)` trims the text as today, then:

| Text | Today | Proposed |
| --- | --- | --- |
| `2.5`, ` 7 `, `.5`, `1.`, `-0.0`, `1e3`, `1e-320` | the number | the number, unchanged |
| `+5`, `+2.5` | the number | the number, unchanged (see [A leading `+`](#a-leading-)) |
| `nan`, `inf`, `infinity`, in any case, with or without a sign | NaN or an infinity | `Err("not a number: `inf`")`, the error `abc` gets today |
| `1e400`, `-1e400` | an infinity | `Err("too large for a Float: `1e400`. Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.")` |
| `1e-500`, `-2e-324` | `0.0` or `-0.0` | `Err("too near zero for a Float: `1e-500`. Write 0, or a number no nearer to zero than 5e-324.")` |

- **Why `nan` and `inf` get the same error as `abc`.** To a `Float` read from text they are not numbers, and `not a number: `<text>`` already says so. A program that matches the error's start, or shows it to a person, keeps working and keeps reading plainly.
- **The two new sentences are the ones a server already says** for the same number in a query or a form (`refusal_words.rs`, `NumberInRange` and `NumberNotNearZero`), with the text named in front, as `parse_float`'s errors always name it. One wording, from one place.
- **The signature does not change**: still `String.parse_float() -> Result<Float, String>`. A program already handles `Err`, because `"abc"` and `""` were always errors.

### A leading `+`

`"+5".parse_float()` read `5.0`, and a query, a form, a path or a flag of `corvid act` refused `+5` for a `Float` with "Write a number.", which is wrong advice to a person who wrote one. The owner decided on 2026-12-23 that both take it: **one leading `+` is a number's sign**, in `number_text::float`, so `parse_float` and every reading of request text agree because they are the same function. A second sign (`++5`, `+-5`), or a `+` before something that is not a number (`+inf`, `+`), is not a number. A form and a query write the sign as `%2B`, since a bare `+` in them means a space; a browser does that by itself.

A JSON body is unchanged: JSON has no leading `+`, and the JSON reader refuses it before any field is read. An `Int` read from request text takes one leading `+` the same way, through the same step: the owner decided that on 2026-12-23 (readiness item 319), and it was built as its own pull request.

### A program that means infinity

It says so in its own code, from the text it chose. Corvid has no infinity literal (a literal past the largest `Float` is refused), and this proposal does not add one. "No limit" is an `Option`, which every tier already understands: a form shows it as an empty field, JSON as `null`, an assistant as an absent value.

```corvid
calc read_limit(text: String) -> Result<Option<Float>, String>:
    if text.trim().to_lower() == "none":
        return Ok(None)
    return Ok(Some(text.parse_float()?))
```

A file that writes `inf` for "no limit" is read the same way, with `"inf"` in place of `"none"`: the program names the spelling its data uses, instead of the language guessing it for every program.

### Where else outside text reads as a `Float`

| Where | Reads through | Proposed |
| --- | --- | --- |
| `text.parse_float()`, both engines | `corvid_runtime::string::parse_float` | changes, as above |
| A query, a form, a path, a flag of `corvid act` | `number_text::float` | already refuses these; now takes a leading `+` |
| A JSON body, `--json`, `T.from_json(text)`, a model's typed answer | the JSON reader | unchanged; JSON has no NaN or infinity |
| A person's answer to `ask` for a `Float` (standard input) | its own `raw.parse::<f64>()` in `corvid-runtime/src/human.rs` | reads through `parse_float`, so `nan` there is refused too |

The last row is a second copy of the same reading, found while writing this; under [Single source of truth](../../AGENTS.md#single-source-of-truth) it calls the one function.

## Alternatives considered

1. **Leave it.** Rust, Python, JavaScript and Java all read `"nan"` and `"inf"` as floats. They also let NaN slip through every comparison, which is the failure a language for the hardest work removes. Text from outside is exactly where a value nobody meant arrives. Rejected under "loud failures".
2. **Refuse `nan` only, keep the infinities.** An infinity read from text is as unwritable as NaN (no JSON form, no place in a form, no `Decimal`), and `inf - inf` is NaN on the next line. Rejected: half a fix.
3. **A second function that reads them** (`parse_float_with_specials`, or a flag). A second spelling for a need nobody has shown, against "one obvious way". If a real program needs it, it is added then, with that program as its proof. Rejected for now, and not designed out.
4. **A typed error** (`Err(NotANumber)`, `Err(TooLarge)`) in place of a `String`. Clearer to match on, but it changes the signature of a function every program that reads a number uses, a much larger break than the values it fixes. Rejected; the sentences carry the distinction for a person, and the first word (`not`, `too large`, `too near`) for a program.
5. **Copy the check into `string.rs`.** It would be a second reading of what a `Float`'s text is, beside `number_text::float`, and the two would drift. Rejected under Single source of truth.
6. **Read it and warn.** A warning in a log is read after the program has already acted on NaN. Rejected.

The chosen form closes the last door with the rule and the words the other doors already use, keeps every finite number reading as it does today, and changes no signature.

## Three tiers

- **Backend.** A server, a job and a script read a number from text the way a server reads one from a query: one function, one rule, one set of sentences, on both engines.
- **Interface.** A form's number field never reaches `parse_float`: it is read as request text and already refuses `nan` with "Write a number." under the field. What changes is a field the author declared `String` and parsed themselves: an action that returns the `Err` now gets a sentence the form can show, instead of a NaN that breaks the answer.
- **AI.** A model's typed `Float` answer is JSON and cannot be NaN. A model's text answer that a program parses (a number pulled out of a sentence, a tool's text output) now gets the same refusal, so a model that writes "NaN" or "infinity" is told, not believed. An assistant calling an action that parses its text input is told the same sentence a person is, and can correct the number it sent.

## How native code runs it

`parse_float` is already one function both engines call: the interpreter at `corvid-vm/src/interp/expr.rs` and the native export `corvid_string_parse_float` in `corvid-runtime/src/ffi_bridge/strings.rs` both call `corvid_runtime::string::parse_float`. Changing that function changes both engines in the same commit, with no lowering change. The native export already copies the `Err` text into the `Result`, so the longer sentences need nothing new. `corvid-runtime` already depends on `corvid-public-json`, so `parse_float` calls `number_text::float` directly.

The proof is the existing both-engine test, `crates/corvid-codegen-cl/tests/parity/reading_numbers.rs`. Its `inf`, `-inf` and `nan` lines change from reading `inf -inf NaN` to falling back to `99.0`, and it gains `INF`, `Infinity`, `+nan`, `1e400` and `1e-500`, and one case for each new sentence. Unit tests in `string.rs` hold each row of the table above.

## Stability

Under [What may change](../stability.md), this is a **change of meaning**: a program that calls `"inf".parse_float()` today gets `Ok(inf)`, and after this change gets `Err`. No reference page promised the old answer (`functions.md` says only `Result<Float, String>`, and the book shows `"2.5"`), so a case can be made that it is a new refusal of a mistake. But a program that read `inf` on purpose was correct by what it was given, so this proposal treats it as the stricter kind:

- **The owner approves it in writing**, on this proposal, before it is built. Approved 2026-12-23, to ship in 0.2.7 without a warning release.
- **Run against this repository's programs**, as the page asks: no example, recipe, reference application or book page calls `parse_float` on anything but `"2.5"`. The tests that change are `parity/reading_numbers.rs` (the lines above) and none other found by `git grep parse_float` on 2026-12-23.
- **A warning in the release before** is asked for "wherever the compiler can see the affected code". The compiler cannot see the text a program reads at run time, so there is nothing for a warning to point at. The owner decides whether it ships in 0.2.7 without a warning release, as [a part of a page is sent as a page](a-part-of-a-page-is-sent-as-a-page.md) did.
- **Release notes**, `docs/releases/next-text-never-reads-as-nan-or-infinity.md`, under "What changed meaning", with this heading and body:

> ### `parse_float` refuses NaN, infinities and numbers too near zero
>
> `"nan".parse_float()`, `"inf"`, `"-inf"` and `"infinity"`, in any case, were read as NaN or an infinity, and `"1e400"` as an infinity. They are now `Err("not a number: ...")`, or for `1e400` `Err("too large for a Float: ...")`. `"1e-500"`, which was read as `0.0`, is now `Err("too near zero for a Float: ...")`. Every finite number reads as before. A person's answer to `ask` for a `Float` is read the same way. A query, a form or a JSON body already refused all of these.
>
> **What to do:** if your data writes `inf` or `nan` on purpose, check for that text before `parse_float` and turn it into what you mean, such as `None` for "no limit".

## Slices

1. **`parse_float` reads through `number_text::float`**, on both engines, with the two sentences, the parity test's new lines, the release note and a learnings entry; `number_text::float` takes one leading `+`. Built in #1223.
2. **`ask` for a `Float` reads through `parse_float`**, with a test that `nan` typed at the prompt is refused. Built in the same pull request.

## Out of scope

- **Arithmetic that makes NaN or an infinity.** `1.0 / 0.0` is an infinity, `0.0 / 0.0` and `inf - inf` are NaN, and `x.pow(0.5)` with `x = -1.0` is NaN, on both engines (`float_arith` in `corvid-vm/src/interp/expr.rs` follows IEEE 754 and says so; the native code emits a plain `fdiv`). Only `sqrt` of a negative number stops. So NaN can still be made inside a program; this proposal only stops it coming in from text. It is a larger decision (it changes what correct programs compute) and is readiness item 317.
- **A NaN shown to a model.** A `Float` interpolated into a prompt is written as JSON number text, and NaN is written `null` (`number_text::float_json`), on both engines. That is where arithmetic's NaN surfaces; it belongs with the item above.
- **An infinity or NaN literal, or named constants** such as `Float.infinity`. Not added; "no limit" is an `Option`.
- **A leading `+` on an `Int` in request text** (`?count=+7`). Decided by the owner on 2026-12-23 (readiness item 319) and built in its own pull request: it takes one leading `+`, as a `Float` does.

## The owner's decisions, 2026-12-23

1. **The change of meaning is approved**, to ship in 0.2.7 without a warning release, since no warning can point at text read at run time.
2. **A leading `+`: both take it.** `parse_float` keeps reading `+5`, and a query, a form, a path and a flag of `corvid act` now take it too, through `number_text::float`.
3. **Arithmetic's NaN** is readiness item 317, to be decided in its own proposal.
