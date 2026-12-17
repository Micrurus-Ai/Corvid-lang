# A test declares its approvals

Market readiness, item 4. Decided and built 2026-12-09.

## The problem

`corvid test` ran every test with the approver `corvid run` uses: print the request, read a line from the keyboard. A test that reached an `approve` therefore waited for someone to type `y`. With no terminal attached and its input left open, as under most CI runners, it printed nothing and never ended. With its input closed it read nothing, took that as "no", and denied in silence.

Neither is right for a test. A test is a fixed claim about the program; what a person happens to type is not part of it.

## The design

```corvid
test refund_is_paid:
    approvals: approve all
    result = refund("o1")
    assert result == "refunded o1"

test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") == "refunded o1"   # fails: approval denied for `IssueRefund`
```

**Corrected 2026-12-16.** This example first read `result = try refund("o1") else "not refunded"`. That never worked and no test held it: `try` catches outages, and a person saying no is not one. Under `deny all` a test that reaches the approval fails, as above. Holding that a call *was* refused is designed in [approvals a developer can try and test](approvals-a-developer-can-try-and-test.md), and built on 2026-12-17: `assert refund("o1") stops at IssueRefund`.

- `approvals: approve all` or `approvals: deny all`, as the first line of a `test` or an `eval`, decides every `approve` its body reaches.
- A test or an eval that reaches an `approve` with no such line **fails at once**, naming the approval and both lines it can write. It never asks a person, on a terminal or off one.
- A test that reaches no `approve` needs no line.
- `approvals` stays an ordinary name everywhere else: the line is read only when `approve` or `deny` follows the colon.

## Why this form

- **A decision in the source, never a default.** An approval is a consequential policy ([no hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy)). A test that approved everything unless told otherwise would pass while proving nothing about the approval, and one that denied unless told otherwise is what the closed-input case did by accident.
- **Considered: approve everything in tests.** Shortest, and it hides the one thing an approval is for.
- **Considered: a command-line flag (`corvid test --approve-all`).** The decision would live in the CI file, away from the test it changes, and two tests in one file could not differ.
- **Considered: `mock approve IssueRefund(...) -> true`.** A mock has a typed signature and replaces a tool or a prompt; an approval is neither, and a per-label form is more than most tests need. It is the natural widening (below).
- **Considered: a header clause (`test refund_is_paid approving all:`).** It reads well and makes the header long; the body line is found where setup is read, and matches `missed:` and `retries:` on a schedule.

## Three tiers

- **Backend:** a test covers both sides of an approval without a person.
- **AI:** an agent's dangerous step is tested approved and denied, so "the agent stops when a person says no" is a test and not a hope.
- **Frontend:** nothing yet. A screen test that clicks "approve" belongs with the component model (market readiness, item 46).

## Non-scope, filed

- A decision per approval (`approvals: approve IssueRefund, deny WipeColumn`), and asserting that an approval was asked for with given arguments.
- The same for `corvid test` run from a recorded trace, where the trace's own decisions stand unless the test has a line.
