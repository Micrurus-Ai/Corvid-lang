# A refused form says what was expected and what was found

**What was seen.** An AI tester sent one refused value three ways (readiness item 881). `{"seats": 0}` to a field declared `seats: Int where between(1, 6)` answered with `expected` and `found` beside the `refused` list. `seats=0` in a form, and in a query, answered without them. A caller that read the pair for JSON found nothing for the other two.

**The cause.** `RefusedInput::to_json` wrote the pair only for `RefusedBy::Decoder`. A form's and a query's refusals are `RefusedBy::Text` and `MissingText`, which were given no such words.

**What each way answered before and answers now,** read from `corvid serve` (`main` at `08799f060` before), the keys beside the list:

| Sent | JSON, before and now | Form or query, before | Form or query, now |
| --- | --- | --- | --- |
| a text rule, `customer` empty under `len_between(1, 40)` | `expected: "text of 1 to 40 characters"`, `found: "\"\""` | neither key | `expected: "text of 1 to 40 characters"`, `found: ""` |
| a number range, `seats` as `0` | `expected: "a number between 1 and 6"`, `found: "0"` | neither | `expected: "a number between 1 and 6"`, `found: "0"` |
| a required field left out | `expected: "Int"`, `found: "no value (the field is missing)"` | neither | the same two as JSON |
| an unreadable number, `seats` as `two` | `expected: "Int"`, `found: "a string"` | neither | `expected: "Int"`, `found: "two"` |

**Decisions.**

- *One function makes the pair for every kind of refusal:* `Refused::expected_and_found`. `to_json` writes what it returns. The decoder's refusal gives its own words; text gives the words derived from what the refusal already carries.
- *`expected` is derived, not carried.* The other way was to pass the decoder's `expected` through both servers' readers of text as a new argument: six call sites in two crates. A text refusal already holds why it was refused, and for a built-in rule that reason holds the very words the decoder says (`Why::Rule { allowed }`: both come from `Refinement::in_words`). A choice's options are in the reason too, and are now worded by one function the decoder calls as well (`refusal_words::one_of`). Everything else expects the type. So neither server's reader changed for this, and there is one copy.
- *`found` is the text as it was sent,* not JSON's description of a kind. A form has no JSON kinds. Nothing new is shown: the same text is already in the entry's `found` and `value`.
- *A field left out says JSON's words,* from one constant (`FIELD_MISSING`) the decoder now uses in both places it said them.
- *A rule of the program's own keeps `field` and gets neither key,* as in JSON. `Type.field.check(value)` returned as a refusal is the same.
- *No key is added to an entry of `refused`.* That would need the generated clients, which read every key of an entry.

**Found on the way and fixed, in a commit of its own.** Both servers named the type of a refused text with `Type::display_name`, which renders every declared type as `struct` and keeps `Option`. An entry's `rule`, the key the guide tells a program to branch on, said `struct` for a choice (an option it does not have, or left out) and `Option<Int>` for an optional number, where a JSON body's refusal of the same value said `one of Small, Large`, `Size` and `Int`. The new `expected` would have said `struct` for a choice left out. Both servers now name the type through `corvid_public_json::text_type_name`, which is the decoder's naming made public (`type_name`, now the checker's own renderer with declared names, `Type::display_name_with`), and `Refused::text_refused` words a choice's options as the decoder does. In the built server this is one line in each of `route_runner_exports.rs` and `action_endpoint_exports.rs`.

**Stability.** Two keys are added: "output meant for programs keeps its field names; fields may be added." The `rule` values change under "behaviour that contradicts the reference is a bug and is fixed": `struct` is neither the rule as the source writes it nor a type's name. The release note lists old beside new.

**Checked for other readers of the keys.** Corvid's page scripts (`page_forms/*.js`, `serve_cmd/*.js`), `scripts/`, and the generated clients read entries and `detail`, never `expected` or `found` beside the list. The OpenAPI schema already describes both as optional strings there.

**Two clean-ups in the same pull request, each its own commit.**

- Readiness 957. The interpreter's `build_message_segments` carried its own copy of the rule that turns what a continuation adds to a prompt's text into one more user message, and wrote the text that stands for an image as a literal. It now calls `MessageSegments::continued` and `corvid_ast::prompt_template::IMAGE_IN_TEXT`, which native code uses. Nothing a model is sent changes.
- Readiness 959. `standard_tools` in `corvid-driver` was reported as never used. It is not dead and no call went missing: it was added with one caller, the test `every_standard_tool_a_build_refuses_names_its_module`, in the change that made a build's refusal name the module (#1415). A build asks about one tool at a time with `standard_module_of_tool`. The function is now compiled for tests only.

**Still open, reported and not filed here.**

- A list sent in a form or a query whose item is not of its type is found as its first text, even when a later text is the one refused: `days=1&days=x` for a `List<Int>` answers `found: "1"`, `value: "1"`, `rule: "List<Int>"`. JSON names the item (`days[1]`) and says `Int`. It was so before this change.
- A route declared `form` answers `multipart/form-data` with `415 unsupported_media_type`, "expected application/x-www-form-urlencoded". If that is meant, the guide should say a form is URL-encoded only.
- `Type.field.check(value)` returned as a refusal has no `expected` or `found` beside the list even when the field's rule is a built-in one, because it is carried as a rule with its own words.

**Proof.** Seen failing first: with the tests written and the fix not wired in, 4 of the 20 `refused_input` unit tests failed and both server tests failed (`0 passed; 2 failed`), each on a form's answer with no `expected`. What ran after is in the pull request.
