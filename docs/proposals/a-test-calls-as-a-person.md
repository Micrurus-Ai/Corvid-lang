# Call an action as a person in a test

Proposed on 2026-12-17. This spelling needs grammar review for one working day before implementation.

A button and an assistant can both ask to take a card. The test should tell us whose name the action writes and whether that person can take it. Today an ordinary program cannot construct a Caller. Keep that guarantee.

```corvid-fragment
action owner(by: Caller) -> String requires permission("board.edit"):
    return by.display_name

test editor_takes_credit:
    caller:
        id: "ana"
        display_name: "Ana"
        permissions: ["board.edit"]
    assert owner() == "Ana"

test reader_cannot_take_credit:
    caller:
        id: "lee"
        display_name: "Lee"
        permissions: ["board.view"]
    assert refused owner() because forbidden

test visitor_must_sign_in:
    caller: signed_out
    assert refused owner() because signed_out
```

## Meaning

Allow one caller beside approvals, before the first assertion. Require a nonempty id, display name and explicit permission list for a signed-in person. Accept optional roles and tenant when the app uses them. No roles means no role grants. A missing tenant cannot satisfy a tenant requirement. Reject duplicate fields and unknown roles at their lines. Keep existing tests without a caller on their current path. A call needing an injected Caller in such a test should point to the missing caller line.

Only a direct action call in the test uses this entry point. Check its public inputs, omitting the server-supplied Caller wherever it occurs. Evaluate the same policy even for an action with no Caller parameter. A refusal assertion succeeds only for the stated access decision. A wrong input, an approval request, a returned Err or a crash fails the test. Refusing must happen before any action effect. A normal assertion reports an unexpected refusal with the action and missing permission.

## One decision in both runners

Factor the decision on an authenticated identity out of the server's enforce_route_policy path. Keep transport checks such as cookies and CSRF at the HTTP boundary. Use the same role expansion, policy decision and conversion to Caller for HTTP and tests. The test supplies identity facts directly for this call. Never create a session or change process-wide identity. Preserve the existing rules for nested calls and assistant confirmations. A caller grants no assistant access by itself.

Lower the fixture and expected decision as test metadata. Both the interpreter and native test harness pass it to the shared entry check, then invoke the action with the resulting arguments only if admitted. Drop the fixture on every exit. Compare with real HTTP calls for the same identities, including the absence of a write on refusal.

## Alternatives and slices

A public Caller constructor would let application code invent an identity. A server per test would require sign-in infrastructure for a local assertion. A fixture per assertion would repeat the person's details and obscure changes of identity. Use separate tests for different people.

1. After review, specify the grammar, formatter, diagnostics and public call signature together. Reject a second caller, a supplied Caller argument and a fixture outside a test.
2. Share the decision and run allowed, signed-out and forbidden cases through both runners and the server. Include role and tenant checks, an action without Caller and concurrent tests with distinct people.
3. Before shipping, test approval and identity independently, prove a denied write leaves the card unchanged and document the examples. Keep testing actual sign-in and CSRF through HTTP.

## Built

**Slices 1 and 2 built 2026-12-21** (readiness item 197, [dev-log](../../dev-log/2026-12-21-a-test-calls-an-action-as-a-person.md)). The grammar is the one above, with `roles` and `tenant` optional fields of the block and `caller:` and `approvals:` heading the body in either order. The decision is `corvid_runtime::route_policy::decide_access`: `corvid serve`'s `authorize_actor` and the interpreter's check of a passed `Caller` now decide through it, and a test's direct call to an action does too. A denied write leaves the table unchanged, held by a test. What stays narrow, each with a widening on the [backend roadmap](../backend-ai-roadmap.md):

- **An `eval` cannot have a `caller:` line**; it is a parse error that says to write a `test`.
- **No `requires` names a tenant**, so `tenant` only fills `Caller.tenant`; there is no tenant check to make yet.
- **Tests run on the interpreter only**, as every `corvid test` does, so the "both runners" of slice 2 is one runner. The decision lives in `corvid-runtime`, where native code already reads `missing_authority`.
- **Not compared with real HTTP calls** in one test; the server's decision is the same function, and its own tests still hold its HTTP answers.
- **A call to an action through a function value** in a test is not decided; only a call by the action's name is. `assert refused` refuses anything else when the file is checked.
