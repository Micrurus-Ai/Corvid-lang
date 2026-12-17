# A test can hold that a call stopped at a refused approval

2026-12-17. Market readiness item 169; slice 1 of [approvals a developer can try and test](../docs/proposals/approvals-a-developer-can-try-and-test.md), built after the proposal's working day passed with no objection.

## What was done

```corvid
test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") stops at IssueRefund
```

`assert <call> stops at <Label>` passes when the call asked for the approval `<Label>`, was told no and stopped there, so nothing after that `approve` line ran. It fails with a sentence that says which when:

- the call returned (`the call did not stop at \`IssueRefund\`: it returned "refunded o1"`);
- the call stopped at another approval (`the call stopped at the approval \`CloseAccount\`, not at \`IssueRefund\``);
- the call stopped for another reason. A test with no `approvals:` line is told to write one.

A label nothing in the file asks for is refused when checked (E0111, as for `assert approved`).

- Grammar: `assertion ::= 'assert' expr 'stops' 'at' IDENT NEWLINE`, in `grammar.md` with its evidence in the drift test.
- The parser, resolver, dependency graph, checker, lowering, test runner and the places that list an assertion's expressions all have the new form. `test_trace` needs nothing, because the assertion runs code and is not read from a trace.
- E0111's message read "eval trace assertion references unknown approval label", which is compiler jargon and was wrong for the new form. It now says "the assertion names the approval `X`, which nothing in this file asks for". The error reference is regenerated.
- The testing chapter shows the refused test beside the approved one. The earlier proposal that showed a `try` form, which never worked, now points to this one.

## Decisions

- A call told no is a decision, not an outage, so `try` still does not catch it. A program must not route around a person's no; a test needs only to observe it.
- The assertion takes any expression and does not require a call. It is checked as any expression, and what stops is whatever the expression runs.

## Tested

- `corvid-driver/tests/test_approvals.rs`, three new tests:
  - a denied call passes;
  - the three ways it fails, each by its exact sentence;
  - an unknown label is refused.
  The new tests cannot pass on the code before this change, because the parser did not know `stops at`. 8 passed.
- `corvid-syntax` (292, including the grammar drift test), the book's snippets, the checker's eval tests and the error reference: passed. `cargo check --workspace` is clean.
- By hand: `corvid fmt --check` leaves the form as written, and `corvid test` passes it.
- Not tested: an `eval` block using the form. It goes through the same runner, but no test holds it there.

## Where it runs

A test is a tool: it runs on the interpreter, and the rule that a feature runs in native code does not apply to it. What it holds is the same action a form and an assistant call.
