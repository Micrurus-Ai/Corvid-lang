# A `Float` too small to hold is refused, not made zero

Status: **decided and built in the same pull request.** Readiness item 273, issue #1155. It follows [a refused number is reported as it was sent](../releases/next-a-refused-number-is-reported-as-sent.md) (item 261), which keeps the text of a number sent in JSON in reach of the decoder.

## What is wrong today

```corvid
traces: none

type Reading:
    level: Float where between(0.000001, 1)

action record(reading: Reading) -> Float requires anyone:
    return reading.level

server lab:
    route GET "/level" query Reading -> json Float:
        return query.level
```

`POST /actions/record` with `{"level": 1e-500}` reads `level` as `0.0`. The rule then refuses it with "Write a number between 0.000001 and 1.", a refusal of a number nobody sent. Without the rule, the program holds `0.0` and goes on: it divides by it, stores it, or tells an assistant the reading was zero. The same happens to `?level=1e-500` in a query, to a form's field, to a flag of `corvid act` and to `Reading.from_json(text)`, on `corvid serve` and on a built server alike.

A `Float` rounds: `0.1` is held as the nearest 64-bit float, and that is what a `Float` is. Rounding a number that is not zero *to* zero is something else. It changes what the number is (a division by it, its logarithm, a test `level > 0`), and nothing tells anyone.

## The change

A `Float` refuses a number that is not zero but reads as zero. It is told:

> Write 0, or a number no nearer to zero than 5e-324.

`5e-324` is the smallest number a `Float` holds above zero (it reads as `4.9406564584124654e-324`), written as a person would type it. The refusal is `400`, like any refused value, and its entry carries `value` as it was sent (`1e-500`) and `found` as "the number 1e-500, too near zero to hold".

A number written as zero in any spelling (`0`, `0.0`, `-0.0`, `0e5`, `0.000`) is zero and is taken, as before. A number a `Float` holds as a *subnormal* (`1e-320`, held as the nearest float, with fewer significant digits than a larger number keeps) is taken, rounded, as before (see the alternatives).

While here, request text (a query, a form, a path, a flag) that names a number too large for a `Float` (`1e400`) was refused with "Write a number.", which tells a person who wrote a number to write one. It is now told:

> Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.

That is the same fix item 261 made for an `Int` ("Write a whole number between ..."). A JSON body's `1e400` is refused already, as JSON the reader cannot read, before any field is looked at; that refusal does not name the field, filed as item 281.

## Where a `Float` is read

Every one reaches the same two functions, so there is one rule and one sentence:

| Where | How it is read | What decides |
| --- | --- | --- |
| A JSON body to a route or an action, both servers | `corvid_public_json::sent_json::SentJson::read`, then the one decoder | `decode.rs`, `Type::Float`: a number read as `0.0` is checked against its text as sent (`sent_json::number_as_sent`) by `number_text::float` |
| `corvid act --json` | the same | the same |
| `T.from_json(text)`, both engines | `decode_text`, through `SentJson` | the same |
| A query, a form, a path, both servers | `request_text::request_text_json` | `number_text::float` |
| A flag of `corvid act` | `request_text::request_text_json` | `number_text::float` |

`number_text::float(text)` reads the number's text: it says whether the text is a number, whether a `Float` holds it, and if not, whether it is too large or too near zero. The decision about zero is read from the digits (is any digit before the exponent not `0`?), never from the float, which is the very thing that lost it. The check in the decoder runs only for a number held as the float `0.0`, so a body with no zero `Float` in it costs nothing more; one that has one reads its text once, as a refusal does.

**Not changed:** a program's own `"1e-500".parse_float()` still reads `0.0`. That is a function a program calls on text it holds, not a value sent to it, and what it does with text it cannot read is item 243 (NaN and infinities from `parse_float`), which should decide this case with it. A model's answer read into a `Float` (a prompt's typed return) is read from a `Value` with no text kept, so `1e-500` there still reads `0.0`; it is named under "Not covered" on the item.

## Alternatives

1. **Leave it: a `Float` rounds, and zero is the nearest float.** True, and silent. A nonzero number becoming zero is the one rounding that changes what a value *is*, and an exact language does not do it without a word. A rule like `between(0.000001, 1)` then speaks about a number that was not sent. Rejected: against "loud failures" and "exact semantics".
2. **Refuse a subnormal too** (`1e-320`), so every `Float` taken keeps its full 15 to 17 significant digits. It would make the boundary `2.2250738585072014e-308`. But a `Float` a program computes can be subnormal, and Corvid writes it in JSON as the shortest text that reads back as that same float (`5e-324`). Refusing subnormals would refuse a value Corvid itself wrote, so a value sent from one Corvid program to another, or stored and read back, would be refused. A subnormal is a rounded nonzero number, which is what any `Float` is; it is never made zero, never changes sign. Rejected: it breaks the round trip of the language's own values for a precision a `Float` never promised.
3. **Refuse a number too large too** (`1e400` to infinity). Done already: a JSON body's is refused by the JSON reader, and request text's by `request_text_json`, which refuses anything not finite. This change only gives request text's refusal the right words.
4. **Read it and warn** (a log line, a trace event). A warning nobody reads is silence with extra steps, and a program has already acted on `0.0`. Rejected.
5. **Hold it exactly.** A `Float` is the 64-bit float, and a program that needs exact numbers declares a `Decimal`.

The chosen form refuses the one case where reading changes what the number is, keeps every value Corvid writes readable, and says the fix in one sentence.

## Three tiers

The backend reads the number once, in the one decoder, for both servers and both engines. The interface's form gets the same sentence under the field as a JSON caller gets as `message`, and the field keeps what the person typed. An assistant calling the action is told the same sentence, with `value` as it sent it, so it can correct its own number; it is never told a rule about a number it did not send.

## Stability

[What may change](../stability.md) says a new refusal of what was a mistake all along is a fix: a program that was correct is unaffected, since no correct program could rely on reading `1e-500` as zero. It is still a change to what a server answers (`200` before, `400` now, for these numbers), so the release notes give it its own entry: `docs/releases/next-a-float-too-small-to-hold-is-refused.md`.

## Out of scope

- A JSON body's number too large for a `Float` is refused as unreadable JSON, not at its field (item 281).
- `parse_float` on a program's own text (item 243).
- A model's typed answer (read without its text).
