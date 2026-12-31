# What a refused input says: every sentence, old beside new

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself. It lists every sentence a served application says when it refuses a value a caller sent, as it was in 0.2.6 and as it is now.

## What changed

A value a request sent can be refused in a JSON body, a form, a query, a path, or a flag of `corvid act`. In 0.2.6 the sentence that said so depended on how the value arrived: a number out of range was `must be a number between 1 and 6` in a JSON body and `` `0` is not a number between 1 and 6 `` in a form. Now each refusal has one sentence, the same everywhere, on `corvid serve` and on a built server.

- **An entry's `message`** is one whole sentence that says what to write: `Write a number between 1 and 6.` It has no field name, no value, no code marks and no type's name, so a page can put it under the field as it is. The field's name is in `path` and `label`, the value in `value`, and the rule in `rule`.
- **`detail`** is made from the list: the first refused value's `path` in code marks, its sentence, and how many more values were refused: `` `date`: Write the date as 2027-03-13. (1 more value was refused.) `` It no longer names the type that declares the field (`NewSignUp.date`) or the calc that refused it.
- **A rule of your own** says the words after `else`, and nothing else. A rule with no `else` says `This value is not accepted.`, where it said ``must satisfy `is_workshop_date` ``.
- **The page a refused form comes back on** shows the sentence alone under the field, and `label: sentence` in the list at the top. It does not repeat the label under the field.
- **`corvid act`** prints one line for each refused value: ``error: `--seats`: Write a number between 1 and 6.``

## What did not change

No key was added, removed or renamed, and no `error` code or status changed. `rule`, `path`, `in`, `label`, `value`, `missing` and `found` in an entry, and `expected`, `found`, `path`, `parameter`, `field`, `rule` and `message` beside the list, hold what they held.

The error a program gets when it builds a value that breaks a rule in its own code (`` `Invoice.amount` must be between(0.01, 100000), but this value is 0.009 ``) is not a refused input and is unchanged. So is what `T.from_json` returns in a `JsonError`.

## If your code read the words

The words of `message` and `detail` are for a person. [What may change](../stability.md) says output meant for people may be reworded at any time, and that field names stay. A program that compared `message` or `detail` to exact text was reading words for a person: read `rule` (what refused the value, as the source writes it), `path` (where the value sits), `in` (which part of the request) and `missing` instead. Those did not change.

## Every sentence

The tables are written by a test from the code that refuses each value (`crates/corvid-public-json/src/refused_input/every_sentence.rs`), which also holds each new sentence. The words before are the ones the tests on 0.2.6 held.

<!-- written by the test `the_release_notes_list_every_sentence`: begin -->

### A built-in rule

| Refused | `message` before, in a JSON body | `message` before, in a form, a query or a flag | `message` now, everywhere |
| --- | --- | --- | --- |
| `between(1, 6)` on an `Int`, sent `0` | `must be a number between 1 and 6` | `` `0` is not a number between 1 and 6 `` | `Write a number between 1 and 6.` |
| `between(5, 5)` on an `Int`, sent `4` | `must be the number 5` | `` `4` is not the number 5 `` | `Write the number 5.` |
| `between(0.01, 100000.00)` on a `Decimal`, sent `0.009` | `must be a number between 0.01 and 100000.00` | `` `0.009` is not a number between 0.01 and 100000.00 `` | `Write a number between 0.01 and 100000.00.` |
| `at_most_places(2)` on a `Decimal`, sent `1.005` or `1.500` | (the rule is new) | (the rule is new) | `Write an amount with at most 2 decimal places.` |
| `at_most_places(1)` on a `Decimal`, sent `0.25` | (the rule is new) | (the rule is new) | `Write an amount with at most 1 decimal place.` |
| `at_most_places(0)` on a `Decimal`, sent `7.0` | (the rule is new) | (the rule is new) | `Write an amount with no decimal places.` |
| `between(0.01, 100000.00) and at_most_places(2)`, sent `1.005` (too many places), `100000.01` (out of range) or `0.001` (both) | (the rule is new) | (the rule is new) | `Write a number between 0.01 and 100000.00 with at most 2 decimal places.` |
| `len_between(1, 40) and not_blank`, left empty | `must be text of 1 to 40 characters that is not blank` | `an empty value is not text of 1 to 40 characters that is not blank` | `Write text of 1 to 40 characters that is not blank.` |
| `len_between(1, 80)`, left empty | `must be text of 1 to 80 characters` | `an empty value is not text of 1 to 80 characters` | `Write text of 1 to 80 characters.` |
| `len_between(6, 6)`, sent `abc` | `must be text of exactly 6 characters` | `` `abc` is not text of exactly 6 characters `` | `Write text of exactly 6 characters.` |
| `len_between(0, 1)`, sent `abc` | `must be text of at most 1 character` | `` `abc` is not text of at most 1 character `` | `Write text of at most 1 character.` |
| `not_blank`, sent spaces | `must be text that is not blank` | `` `   ` is not text that is not blank `` | `Write text that is not blank.` |
| `len_between(1, 2)` on a list, sent three items | `must be a list of 1 to 2 items` | `a list of 3 items is not a list of 1 to 2 items` | `Send a list of 1 to 2 items.` |
| `between(1, 6) else "Book 1 to 6 seats."` on an `Int`, sent `0` | (the rule is new) | (the rule is new) | `Book 1 to 6 seats.` |
| `len_between(1, 40) and not_blank else "Give your name."`, left empty | (the rule is new) | (the rule is new) | `Give your name.` |
| `between(0.01, 100000.00) and at_most_places(2) else "Write an amount to the cent."`, sent `1.005` | (the rule is new) | (the rule is new) | `Write an amount to the cent.` |
| `len_between(1, 2) else "Pick one or two."` on a list, sent three items | (the rule is new) | (the rule is new) | `Pick one or two.` |

### A value of the wrong kind

| Refused | `message` before, in a JSON body | `message` before, in a form, a query or a flag | `message` now, everywhere |
| --- | --- | --- | --- |
| `Int`, sent `two` or left empty | `must be Int` | `` `two` is not a whole number; `` is not a whole number `` | `Write a whole number.` |
| `Int`, sent `8.0` | `must be Int` | `` `8.0` is not a whole number `` | `Write a whole number, with no decimal point.` |
| `Int`, sent a whole number too large to hold | `must be Int` | `` `9223372036854775808` is not a whole number this program can hold `` | `Write a whole number between -9223372036854775808 and 9223372036854775807.` |
| `between(1, 6)` on an `Int`, sent a whole number too large to hold | `must be Int` | `` `18446744073709551615` is not a whole number this program can hold `` | `Write a number between 1 and 6.` |
| `between(1, 6) else "Book 1 to 6 seats."` on an `Int`, sent a whole number too large to hold | `must be Int` | `` `18446744073709551615` is not a whole number this program can hold `` | `Book 1 to 6 seats.` |
| `Float`, sent `two` | `must be Float` | `` `two` is not a number `` | `Write a number.` |
| `Bool`, sent `yes` | `must be Bool` | `` `yes` is not `true` or `false` `` | `Write true or false.` |
| `String`, sent a number | `must be String` | (cannot be sent so) | `Write text.` |
| `String`, sent text with a NUL character in it | (it was taken) | (it was taken) | `Write text without a NUL character (the character with the number 0).` |
| `Decimal`, sent `12,50` or left empty | `must be Decimal` | `` `12,50` is not Decimal; `` is not Decimal `` | `Write an amount such as 12.50.` |
| `Decimal`, sent a JSON number | `must be Decimal` | (cannot be sent so) | `Write an amount as text, such as "12.50".` |
| `Duration`, sent `an hour` | `must be Duration` | `` `an hour` is not Duration `` | `Write a length of time such as PT1H30M.` |
| `Instant`, sent `tomorrow` | `must be Instant` | `` `tomorrow` is not Instant `` | `Write a date and time such as 2026-07-11T08:30:00Z.` |
| `TimeZone`, sent `here` | `must be TimeZone` | `` `here` is not TimeZone `` | `Write a time zone such as Europe/Berlin.` |
| `ZonedTime`, sent `tomorrow` | `must be ZonedTime` | `` `tomorrow` is not ZonedTime `` | `Write a date and time with its time zone, such as 2026-03-29T03:30:00+02:00[Europe/Berlin].` |
| `Currency`, sent `euro` | `must be Currency` | `` `euro` is not Currency `` | `Write a currency code such as EUR.` |
| `Locale`, sent `?` | `must be Locale` | `` `?` is not Locale `` | `Write a language tag such as de-DE.` |
| `Bytes`, sent `?` | `must be Bytes` | `` `?` is not Bytes `` | `Write bytes as base64url text.` |
| a choice with no data (`Starter`, `Main`, `Dessert`), sent `Soup` | `must be one of Starter, Main, Dessert; must be Course` | `` `Soup` is not one of Starter, Main, Dessert `` | `Choose one of Starter, Main, Dessert.` |
| a choice with data (`Card`, `Cash`), sent its name alone | `must be Payment` | (cannot be sent so) | `Send an object whose variant is one of Card, Cash.` |
| a choice with data, sent an object whose `variant` it does not have | `must be one of Card, Cash` | (cannot be sent so) | `Choose one of Card, Cash.` |
| a list, sent text | `must be List<String>` | (cannot be sent so) | `Send a list.` |
| a record, sent text (a field, or the whole body) | `must be Address; must be NewSignUp` | (cannot be sent so) | `Send an object.` |
| a map whose keys are not text, sent text | `must be Map<Int, String>` | (cannot be sent so) | `Send a list of pairs, each a key and its value.` |
| a `Result`, sent text | `must be Result<Int, String>` | (cannot be sent so) | `Send an object with ok or err.` |
| `Nothing`, sent text | `must be null` | (cannot be sent so) | `Send null.` |
| a `Secret`, which has no JSON form | `` must be a type with a JSON form (`Secret` has none) `` | (cannot be sent so) | `This value is not accepted.` |

### Nothing sent, a key that is no field, a name given twice

| Refused | `message` before, in a JSON body | `message` before, in a form, a query or a flag | `message` now, everywhere |
| --- | --- | --- | --- |
| nothing sent for a required field or parameter | `is required` | `` is required (on the form: `Fill this in.`; on a failure page: `Seats is needed.`) `` | `Fill this in.` |
| a key the type does not declare | `` must be no field (`NewSignUp` declares no `seat`) `` | (cannot be sent so) | `This is not a field of what is expected here.` |
| a name that holds one value, given twice in a form, a query or flags | (cannot be sent so) | `` form param `tag` is given 2 times, but holds one value `` | `Give one value here.` |

### A rule of the program's own

| Refused | `message` before, in a JSON body | `message` before, in a form, a query or a flag | `message` now, everywhere |
| --- | --- | --- | --- |
| `where is_workshop_date else "Write the date as 2027-03-13."` | `Write the date as 2027-03-13.` | `Write the date as 2027-03-13.` | `Write the date as 2027-03-13.` |
| `where is_workshop_date`, with no `else` | `` must satisfy `is_workshop_date` `` | `` must satisfy `is_workshop_date` `` | `This value is not accepted.` |

### `detail`

| Refused | `detail` before | `detail` now |
| --- | --- | --- |
| a JSON body, a built-in rule first | `` at `seats`: expected a number between 1 and 6, found 0 `` | `` `seats`: Write a number between 1 and 6. `` |
| a JSON value inside one of an action's several parameters | `` parameter `order`: at `pairs`: expected Int, found a string `` | `` `order.pairs`: Write a whole number. `` |
| a form's field with no `shown as` | `` form param `seats`: `0` is not a number between 1 and 6 `` | `` `seats`: Write a number between 1 and 6. `` |
| a form's field with `shown as "Seats"` | `Seats must be a number between 1 and 6.` | `` `seats`: Write a number between 1 and 6. `` |
| a query's field | `` query param `seats`: `0` is not a number between 1 and 6 `` | `` `seats`: Write a number between 1 and 6. `` |
| a query's or a form's field that was not sent | `` missing query param `seats` `` | `` `seats`: Fill this in. `` |
| a name given twice | `` query param `tag` is given 2 times, but holds one value `` | `` `tag`: Give one value here. `` |
| a rule of the program's own, with `else` | `` `NewSignUp.date`: Write the date as 2027-03-13. (this value is "tomorrow", which `is_workshop_date` refuses) `` | `` `date`: Write the date as 2027-03-13. `` |
| a rule of the program's own, with no `else` | `` `NewSignUp.date` must satisfy `is_workshop_date`, and this value does not: "tomorrow" `` | `` `date`: This value is not accepted. `` |
| two values refused | (the first value's sentence alone) | `` `date`: Write the date as 2027-03-13. (1 more value was refused.) `` |
| three values refused | (the first value's sentence alone) | `` `seats`: Write a number between 1 and 6. (2 more values were refused.) `` |
| a whole body that is not an object | `expected NewSignUp, found a string` | `Send an object.` |
| an action's input that is not an object | `the input is a JSON object with one field per parameter` | `Send an object.` |
| an action's input with a key that is no parameter | `` `seat` is not a parameter of `sign_up` `` | `` `seat`: This is not a field of what is expected here. `` |
| a path value (`/orders/{id}`, asked `/orders/x`) | `` id: `x` is not a whole number `` | `` `id`: Write a whole number. `` |

<!-- written by the test: end -->

The two tables below are written by hand. What is printed and shown now is held by tests that run the command and a real server (`act_command.rs`, `serve_refusals_in_words.rs`, and `a_refusal_says_one_sentence_on_both_servers.rs` for a built server); what was printed and shown before is from the tests and the code of 0.2.6.

## `corvid act`

| Refused | Printed before | Printed now |
| --- | --- | --- |
| a flag a built-in rule refuses | ``error: `--seats` `0` is not a number between 1 and 6`` | ``error: `--seats`: Write a number between 1 and 6.`` |
| a flag that is not of its type | ``error: `--seats` `two` is not a whole number`` | ``error: `--seats`: Write a whole number.`` |
| a flag that was not given | ``error: `--seats` is required`` | ``error: `--seats`: Fill this in.`` |
| a flag a rule of your own refuses, when it is the only refusal | ``error: `NewSignUp.date`: Write the date as 2027-03-13. (this value is "tomorrow", which `is_workshop_date` refuses)`` | ``error: `--date`: Write the date as 2027-03-13.`` |
| a value in `--json` | ``error: at `seats`: expected a number between 1 and 6, found 0`` (the first value only) | ``error: `seats`: Write a number between 1 and 6.`` (one line for each refused value) |

## The page a refused form comes back on

| Where | Shown before | Shown now |
| --- | --- | --- |
| under a field a built-in rule refuses, the field having no `shown as` | `"0" is not a number between 1 and 6.` | `Write a number between 1 and 6.` |
| under a field a built-in rule refuses, the field having `shown as "Your name"` | `Your name must be text of 1 to 40 characters that is not blank.` | `Write text of 1 to 40 characters that is not blank.` |
| under a field a rule of your own refuses, the field having `shown as "Which Saturday"` | `Which Saturday: Write the date as 2027-03-13.` | `Write the date as 2027-03-13.` |
| under a field left empty | `Fill this in.` | `Fill this in.` |
| in the list at the top, a field with no `shown as` | `Seats: "0" is not a number between 1 and 6.` | `Seats: Write a number between 1 and 6.` |
| in the list at the top, a field with `shown as` | `Your name must be text of 1 to 40 characters that is not blank.` | `Your name: Write text of 1 to 40 characters that is not blank.` |
| the page shown when the form cannot be drawn again, or a page load's query is refused | `Seats must be a number between 1 and 6. This is 0.`; `Seats is needed.` | `Seats: Write a number between 1 and 6.`; `Seats: Fill this in.` |
