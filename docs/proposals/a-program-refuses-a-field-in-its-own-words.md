# A program refuses a field in its own words

**Status:** proposed 2026-12-30. Nothing here is built. It adds a method and changes no existing program. Market readiness item 1169, found by three of the five AI testers of the third round.

## The problem

A field's rule sees one value. Many answers of "no" need more than that: an end before its start, a name already taken, a phone number that a Python function turns down. The program knows which field is wrong and what to say, and has no way to say it as a refusal of that field.

Only `Type.field.check(value)` makes a `Refused`, and it says the rule's words. So the testers declared a type for it, such as `SignupError` with a case `BadPhone(String)`. The person who sent the form then sees the error on a page of its own. The form, and what they typed, are gone. A client gets an error it has to learn, where a refused input names its field in a shape it already reads.

## The design

```corvid-fragment
type NewBooking:
    room: String where not_blank
    starts: Instant
    ends: Instant

action book_room(booking: NewBooking) -> Result<Booking, Refused> requires authenticated:
    if booking.ends <= booking.starts:
        return Err(NewBooking.ends.refuse(booking.ends, "The end must be after the start."))
    return Ok(Booking.add(booking.room, booking.starts, booking.ends))
```

**`Type.field.refuse(value, words)` is a `Refused`** of that field, saying `words`. It stands beside `Type.field.check(value)`: the same place to write it, the same value to give it, and the same record.

- `field` is the field's name, `message` is the words, and `found` is the value as `check` shows it.
- `rule` is `program`, since no declared rule refused the value. A client that groups refusals by rule can tell these apart.
- A field with no rule can be refused too. `check` on one is a compile error, because there is nothing to ask.

Everything after that exists already, because it is what is done with a `Refused` today:

| Who asked | What they get |
| --- | --- |
| A person with a form | The form again with what they typed, and the words beside the field |
| A client | `400` and the `refused` list it reads for any wrong input |
| An assistant | A tool error that names the field, which it can correct |
| `corvid act` | "error: `--ends`: The end must be after the start.", and exit code 1 |

To refuse several fields at once, return `Result<T, List<Refused>>`, as with `check`.

A Python function's "no" becomes a field's:

```corvid-fragment
    return match tidy.tidy_phone(new.phone):
        Ok(phone) -> Ok(Volunteer.add(new.name, phone))
        Err(_) -> Err(NewVolunteer.phone.refuse(new.phone, "Write a phone number of 7 to 15 digits."))
```

### What the compiler holds

- The field exists, so a renamed field points at every refusal of it.
- `value` has the field's type, so the answer cannot show a value of another kind.
- A field that is or holds a `Secret` is refused by the compiler, as `check` refuses it: the answer would show it.
- `words` is a `String`. Text that is blank when it runs is replaced by "This value is not accepted.", so nobody is refused in silence.
- The method is pure. It does not hide where a value came from: words that hold untrusted text, or a grounded value's, keep that mark, as any text does.

### On both engines

The record is made in the runtime crate that `check` uses on both, so the interpreter and native code get one implementation, and one test runs the program on `corvid serve` and as a built server.

## Alternatives

- **A constructor, `Refused("ends", "The end must be after the start.")`.** The field's name would be text, which nothing checks: a renamed field leaves the sentence beside no control.
- **`refuse(words)` without the value.** Shorter, but the answer could not say what was refused. A program that tidied the value first would seem to refuse what the person typed.
- **A rule over two fields, in the type:** `where ends > starts`. It would be better still for this one case, since a form could check it before sending. It cannot say that a name is taken, or what Python said. It can come later and does not replace this.
- **A sentence on an error's case.** It exists (`@ui(message: ...)`) and suits an error that is about no field. It draws no form.
- **Raising an error.** Corvid returns what can go wrong.

## Scope

In: the method on both engines, the answer to every kind of caller, the reference, the book's chapter on errors, and an example that uses it for two fields and for a value from Python.

Out: rules over two fields in a type, and refusing something that is not a field.

## How it will be proved

One program on both servers: a rule over two fields, a taken name and a Python "no", each sent as a form, as JSON, by an assistant and with `corvid act`. The answers are compared whole. A field that does not exist, a value of the wrong type and a `Secret` are refused by the compiler.
