# A rule can be asked before storing

Readiness item 697, slices 2 and 4 of `docs/proposals/ask-a-rule-before-storing.md`.

Three of five testers wrote an action that tidies its input and stores it in a table whose column has a rule. The tidied value broke the rule, nothing was stored, and the caller was answered a bare `500`. The stop is right when the program computed the value wrongly, so it stays. What was missing was a way for the program to handle the case: `Type.field.check(value)`.

## What changed

- `Person.name.check(value)` is `Result<T, Refused>`. The checker resolves the field through its type (a record or a table, local or imported), refuses a field with no rule, a `Secret` field and a value of another type, and records the field for lowering, which never resolves it again.
- `Refused` is a built-in record: `field`, `rule`, `message`, `found`. A program's own `Refused` keeps its meaning, with the warning every hidden built-in gets, said again where `check` is called.
- The interpreter asks the rule with `hold_field`, the function that holds it where a record is built or a row added, and turns its stop into the `Err`. The sentence comes from `corvid_public_json::why_a_rule_refuses`, which words a refused input.
- An action or a `json` route whose error is `Refused`, or `List<Refused>`, answers a returned one `400` through the one writer of refusals. The status is decided in `corvid_abi::action_status`, which now says whether the body is the refusal's (`ReturnedErrorStatus::refusal`), and the body is read from the returned value's public JSON (`corvid_public_json::returned_refusal`), so a built server can call the same two functions.
- A breach nobody checked stays a `500`. `corvid serve`'s log line gains the line to write.
- Native code refuses `check` by name (`NotNativeReason::RuleCheckNotNative`).
- OpenAPI describes the `400`; the contract describes `Refused` and lists no status of a typed error for such an action.

## Decisions

- **A new built-in type, as `JsonError` is, not a record declared in a prelude.** There is no prelude of Corvid source, and the checker's existing rule for a built-in's name (`Type::builtin_named`) already makes a program's own type win. The cost is an arm in each exhaustive match over types, native code's included; there the arms refuse.
- **The lowered call is a builtin method with two literal arguments,** the declaring type's id and the field's name, as a blank form carries its record's id. A new kind of expression would have needed an arm in every walk of the lowered program, in crates this slice does not own. `corvid_ir::rule_check_field` is the one reader.
- **`found` is carried as `value` only when it is that JSON exactly.** A list is shown by its length and a long `Decimal` would be read as another number, so neither is written as `value`.
- **The contract lists no returned-error status for a refusal.** Listing `400` would make a generated client read a refused input's body as a typed `Err`, for the action's own refused input too.
- **An action's entries say `in: body` and `invalid_input` however the input was sent.** The action's runner is shared by a JSON call, a form, an assistant and a durable run, and none of them reads the code; a form is drawn from the entries.
- **No catalog row of its own.** Asking a rule is a commodity feature the tables entry covers; its text now says so.
- **A server build looks for the call first.** `corvid build --target=server` judged the routes and actions before anything else, and refused such a program for an action whose answer "has no native JSON form", which names the type and not the call. The build now asks `rule_check_refusal` first, so the refusal names `Person.name.check(...)`, and one function writes the diagnostic for both places a native build stops.
- **Untrusted text needs no refusal of its own.** A field cannot be declared to hold `Tainted` text, and `Tainted<String>` is not a value of a `String` field, so `check` is never handed it. A test holds that.

## Found and fixed here

- A form drawn again listed each refusal at its top with a link to the field's id, even when the form draws no field of that name: a refusal of the whole request, and now a refusal that names a field the form does not hold. Such a refusal is listed with no link.

## Found and filed

Reported to the integrator, who files them: the entry's `label` does not carry `shown as`; asking every rule of a record at once and a compile-time warning for an unchecked computed value are the proposal's out-of-scope items; an approved request's answer and `corvid act` do not go through the refusal writer.

## Proof

Seen failing first. With the `400` and the log's line taken out, the serve test failed five of five: `422` where `400` was asked, the body `{"err": {...}, "tag": "err"}`, a posted form answered with the page "Add person returned an error" showing the record as JSON, and the log line ending at "refuses)". Before the link was removed, the test for a field the form does not hold failed on the list item. Before the server build looked for the call first, its test failed with "its answer, `Result<Person, Refused>`, has no native JSON form".

What ran and passed is listed in the pull request, with what did not run: the comparison with a built server (ignored until native code builds `check`), a browser (the page drawn again is held as HTML), an approved request's answer, `corvid act` and a durable run that returns a refusal.
