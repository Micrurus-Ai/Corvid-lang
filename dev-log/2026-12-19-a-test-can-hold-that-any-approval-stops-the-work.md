# A test can hold that any approval stops the work

Found by an AI tester on the first test release of 0.2.6 (market readiness, item 214).

## Why

The tester wrote an agent with `approve CallContractor(id)` and no dangerous tool after it, and a test:

```corvid-fragment
test nobody_is_called_without_a_yes:
    approvals: deny all
    assert call_out("c1") stops at CallContractor
```

Checking refused it with E0111. The diagnostic's message and hint, as the driver's test printed them (the command's own framing of them is not shown):

```
message: the assertion names the approval `CallContractor`, which nothing in this file asks for
hint:    use the PascalCase approval label for a dangerous tool declared in this file
```

The agent's own `approve` line asked for it, so the message was not true, and the denied case of that approval could not be tested.

The cause: the check behind `assert approved` and `assert ... stops at` knew an approval only as the label of a dangerous tool (`issue_refund` gives `IssueRefund`). It never read the `approve` lines. An `approve` has never needed a dangerous tool behind it, and the run already stops at any `approve` that is told no.

## The choice

The brief gave two ways: accept any `approve` label, or keep the refusal and make its message true. I took the first, because it is a fix and not a change of design:

- No new syntax.
- No test that passed before changes meaning. Every label accepted before is still accepted (a dangerous tool's label is kept, with or without an `approve` line for it). The check only accepts more.
- The run needed no change. `assert ... stops at` already passes when the call was told no at that approval and fails saying which when it was not, whatever the label.
- It is the same wherever tests run: `corvid test` and `corvid eval` share the one check and the one runner. Tests are a tool that runs on the interpreter, so there is no native half.

## What changed

- The resolver already listed every label written after `approve`, to check `replay ... when approve("Label")`. That list is now part of what it hands on (`Resolved::approval_labels`), and the checker reads it, in this file and in the files it imports, so there is one list of what the program's `approve` lines name.
- Found on the way and fixed: that list was made by a walk of its own that read `if` and `for` and skipped `while` and `atomic:`. An `approve` inside a `while` was unknown to `replay ... when approve(...)`. It now uses the walk every such pass shares (`corvid_ast::visit::walk_block`).
- E0111 keeps its meaning (the assertion names an approval the program never asks for). Its message says "in this program", since imported files count, and its hint says what to write: the name after `approve`.
- `docs/reference/errors.md` regenerated; `docs/book/15-testing.md` says any `approve` line can be named.

After, the file checks with no diagnostic and the test passes. With the label misspelled, E0111 still refuses it:

```
message: the assertion names the approval `CallContracter`, which nothing in this program asks for
hint:    name an approval the program asks for: the name written after `approve`, as `IssueRefund` in `approve IssueRefund(id)`
```

## Tested

- `corvid-driver`, `test_approvals` (11 tests). Three are new and run a file through the path `corvid test` uses: the tester's case passes with `approvals: deny all`; with `approvals: approve all` it fails with "the call did not stop at `CallContractor`: it returned "called c1""; a misspelled label is refused by name with the hint. The first failed before the fix with the message above. The eight that were there pass unchanged.
- `corvid-types`, `an_assertion_may_name_an_approval_with_no_dangerous_tool_behind_it`: `assert approved` and `assert ... stops at` both take the label, and a misspelled one is the only refusal. `eval_unknown_approval_label_is_flagged` passes unchanged.
- `corvid-resolve`, `an_approve_inside_a_while_is_a_label_the_file_asks_for`: failed before the walk was replaced (`UnknownReplayApproval`), passes after. The crate's other unit tests pass.
- The error reference's drift test, after regenerating.
- `cargo check --workspace --all-targets`.

## Not tested

- An `approve` in an imported file named by an assertion in the importing file. The check reads imported files' lists; no test holds it.
- `assert approved <Label>` for such an approval when it runs against a recorded trace: only its check was tested.
- The `corvid` command itself was not run by hand; the driver test calls the function it calls.
- The editor's completion still offers only dangerous tools' labels after `approve`. Not changed.
