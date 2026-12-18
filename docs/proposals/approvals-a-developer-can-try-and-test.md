# Approvals a developer can try and test

Status: proposed 2026-12-16. Readiness items 155, 169, 173 and 186, found by testers building their own applications on 0.2.4. Each section says what is decided and what is built. **One part needs the owner's approval in writing before it is built: a second identical request joining the one that waits (186), which changes what a correct program does.** The new `assert` form (169) is grammar; it waits one working day for an objection before it is built.

## 1. A denied approval can be tested (169)

### What is wrong

```corvid-fragment
test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") == "refunded o1"
```

fails with "approval denied for `IssueRefund`", which is right. Nothing lets a test hold that the refund *was* refused. `try refund("o1") else "not refunded"` does not catch it: a person saying no is a decision, not an outage, and `try` catches outages. The earlier proposal for `approvals:` showed that `try` form as its example of testing a refusal. It never worked, and no test held it. That page is corrected with this one.

### The decision

```corvid-fragment
test refund_is_refused_without_a_yes:
    approvals: deny all
    assert refund("o1") stops at IssueRefund
```

`assert <call> stops at <Label>` passes when the call asked for the approval `<Label>`, was told no, and stopped there. It fails, saying which, when the call returned a value, stopped for another reason, or stopped at a different approval. Because a denied call stops at the `approve` line, passing also means nothing after that line ran: the dangerous tool was not called.

### Why this form

- **It reads as what happened.** The call stops at the approval. A first-time reader needs no page for it.
- **`try` stays narrow.** Letting `try ... else` catch a denial would let a running program carry on down another path after a person said no. A test needs to observe a refusal; a program must not route around one.
- **It sits beside `assert approved <Label>`**, which already holds that an approval was given.

Considered and left: `assert denied IssueRefund in refund("o1")` (the reader must work out what `in` joins); a `Result` from every agent that reaches an `approve` (it would change the type of every such agent for the sake of tests); a line `expects: denial` on the test (it says nothing about which call or which approval).

### Three tiers, and where it runs

A test is a tool: it runs on the interpreter and has no native half. The same assertion holds an action a person's form calls and one an assistant calls, since both are the one action; "the assistant stops when a person says no" becomes a test.

## 2. Development sign-ins survive a restart (173)

### What is wrong

With `--dev-sign-in` and a data directory, a request held for approval survives a restart and the person who asked does not: development sign-ins are kept in memory. Approving the held request answers `requester_lost_access`. It is as documented, and it means approvals that survive a restart cannot be tried on one's own computer.

### The decision

When `corvid serve --dev-sign-in` runs with a data directory, the local users it makes are kept there, beside the sessions and approvals, and read back at the next start **only when `--dev-sign-in` is given again**. Without the flag the file is not opened, so a data directory copied to a real server brings no development user to life. No new syntax and no choice for the developer: the flag already says this computer only, and refuses to start off it.

Not a design with alternatives beyond where the file lives; it is built as an ordinary fix with its test (sign in, ask, restart, approve as a second user).

## 3. An identity for one's own computer only (155)

### What was asked

A program that wants approvals must declare an `identity`, and an `identity` must name a provider, so a tester wrote `provider google` in a program that never uses Google.

### The decision: no new kind of identity

A provider line stays required. A `provider local`, or an identity with none, would be a way to sign in that is declared in source and therefore ships: the one place a development-only sign-in must never be. Today the split is clean. The source says how people sign in for real; the flag `--dev-sign-in`, given by hand on one computer, replaces a provider that has no credentials with a local page. Nothing in a program's text can turn that page on.

What changes is that the developer is told. Where a program needs an identity and has none, the error gives the smallest block to paste, and says that the provider named is not contacted under `--dev-sign-in`. The guide's section on the `identity` block (added 2026-12-16) says the same. That is a message and a paragraph, built without a proposal of their own.

## 4. Asking twice (186)

### What is wrong

The same action with the same input, asked for again by the same person while the first request waits, is held a second time. A reviewer who approves both runs the request twice: two refunds.

### The choice, for the owner

**Decided by the owner on 2026-12-17: (A).** Asked to choose between the three below, the owner answered "1", the first, (A). It is built on both servers and ships with its own heading in the release notes.

- **(A) The second request joins the first. Recommended.** It is answered with the waiting request's own id and status, nothing new is queued, and the reviewer's page shows one request, with "asked again" and the time. A request is the same when the action, the input as sent, and the person are the same, and the first is still waiting. Once the first is approved, denied or expired, asking again is a new request.
- **(B) The second request is refused**, `409`, naming the one that waits. Honest, and a person who pressed a button twice sees an error for a thing that is going fine.
- **(C) It stays as it is**, and the reviewer's page marks the two as identical. The double run stays one click away.

Why (A): nobody who asks twice for one refund means two. The safe reading is also the one with fewer things to decide for everyone. It is the behaviour a retry already has for a call that declares `retries answered for:`, extended to a person pressing the button again.

**This changes what a correct program does**: today a second identical request is its own request. Under [what may change](../stability.md) that needs the owner's approval, its own heading in the release notes, and the old and new behaviour side by side. Until the owner chooses, nothing here is built; (C)'s marking on the reviewer's page is not built either, so that the three are not mixed.

### Both servers

A built server does not hold a request for approval yet: `corvid build` refuses such a route by name. The rule for "the same request" is written in the runtime, once, beside the approval queue, so the built server gets it when it gains held requests, and the test that asks twice and counts what waits then runs on both.

## Slices

1. `assert <call> stops at <Label>`: grammar, checker, runner, the testing chapter, and the correction to the earlier proposal. After one working day with no objection. **Built 2026-12-17**, after the day passed with none.
2. Development sign-ins kept in the data directory.
3. The message and the paragraph for 155.
4. Asking twice, as the owner chooses, on both servers.
