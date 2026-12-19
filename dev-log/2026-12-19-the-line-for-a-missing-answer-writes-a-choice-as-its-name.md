# The line for a missing answer writes a choice as its name

Found by an AI tester on the first test release of 0.2.6 (market readiness, item 215, the half about the server log).

## Why

A prompt returned a `choice` with no recorded answer. `corvid serve` printed the line to paste into `answers/<prompt>.jsonl` with the answer as `{"fields":[],"tag":"variant","type":"Course","variant":"Starter"}`. The book writes the same answer as `"answer":"Tool"`. Both are read, but the tester met two forms for one thing and could not tell which was meant.

## What changed

- The line now writes a choice whose options all carry no data as the first option's name: `"answer":"Starter"`. This holds inside a record, a list and an optional value too. A choice with any option that carries data keeps the object, which is the only form it is read in.
- Which schemas are such a choice is decided in one place. The template is built from the prompt's output schema, so `corvid_public_json::schema::plain_choice_names` sits beside `variant` and `sum`, the functions that write that schema, and reads back what they write. A test asks it and the decoder's `is_plain_choice` about the same types, so the suggestion cannot offer a name the reader would refuse.
- The one writer is `answer_template` in `crates/corvid-runtime/src/llm/recorded.rs`. `corvid run`, `corvid test`, `corvid serve` and a built program all print its line.
- `docs/reference/recorded-answers.md`: the table gives the name for a choice without data and the object for a choice with data, says the object is still read, and the example message shows `"priority":"Urgent"`.

Text, numbers, `Bool`, lists, records and `Option` were checked against the table and already agreed: empty text, `0`, `0.0`, `false`, `[]`, an object of the fields, and an optional value shown filled in.

Nothing an action or a route replies with changed. A reply still writes the object for every choice; changing that is a change to what programs read and is the proposal `a-plain-choice-is-its-name-in-json.md`.

## Noted for later, not done

- `plain_choice_names` is the reading half of what that proposal's second slice needs: when the schema itself becomes a string enumeration for a plain choice, the function and this special case go, and the template's existing `enum` branch writes the name.
- `corvid run --live --record` writes a model's answer into the same files. I did not read that path. The schema a model is shown still asks for the object, so a recorded file most likely holds the object where a pasted line now holds the name. Both are read. Once the proposal is built, the reply, the schema shown to a model and this line could come from one encoder that writes the name.

## Tested

- `corvid-public-json`, `a_schema_is_a_plain_choice_exactly_when_the_reader_takes_a_name`: the schema's answer equals the decoder's for a plain choice and a mixed one; a `Result`, a record and text are not one.
- `corvid-runtime`, `the_line_to_paste_writes_a_choice_with_no_data_as_its_name`: failed before the change (the line held the object), passes after. Covers the whole answer, a record field, an optional field and a choice with data.
- `corvid-cli`, `recorded_answer_template` (2 tests): the new one runs a program whose prompt returns a `choice`, reads the exact line from `corvid run`, pastes it and gets the first option, then writes the object an earlier release suggested and gets that option. The existing one (a choice with data inside a record) passes unchanged.
- The other `recorded` tests of `corvid-runtime`, and `cargo check --workspace --all-targets`.

## Not tested

- A native build printing the line: it calls the same function, and no test here built a program to read its output.
- `corvid serve` printing the line was not run by hand; `serve_recorded_answers` was not re-run because the line it reads holds no choice.
- Windows and macOS.
