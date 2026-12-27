# A rule can be asked before storing

Readiness item 697, slices 2 and 4 of `docs/proposals/ask-a-rule-before-storing.md`.

Three of five testers wrote an action that tidies its input and stores it in a table whose column has a rule. The tidied value broke the rule, nothing was stored, and the caller was answered a bare `500`. The stop is right when the program computed the value wrongly, so it stays. What was missing was a way for the program to handle the case: `Type.field.check(value)`.

## What changed

- `Person.name.check(value)` is `Result<T, Refused>`. The checker resolves the field through its type (a record or a table, local or imported), refuses a field with no rule, a `Secret` field, a `Tainted` field and a value of another type, and records the field for lowering, which never resolves it again.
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

## Found and filed

Reported to the integrator, who files them: `Tainted` fields cannot be asked yet; the entry's `label` does not carry `shown as`; asking every rule of a record at once and a compile-time warning for an unchecked computed value are the proposal's out-of-scope items; an approved request's answer and `corvid act` do not go through the refusal writer.

## Proof

See the pull request for what ran and what did not.
