# The start-up list says what can wait for approval

2026-12-17. Market readiness items 156 and 175, the parts about `corvid serve`'s start-up list.

## What was done

- **Approval addresses only where they apply.** `corvid serve` listed `/__approvals` and its three addresses for every program, so a tester with no approvals was told the program had some. They are listed now only for a program whose requests can wait for approval: an action with an `@approval`, or a route with one. The addresses are still served either way; only the list changes.
- **Actions are marked too.** A route that can wait for approval was marked, an action was not. Both are marked now.
- **The mark is in plain words.** "(approval-gated -> 202 + queued)" now reads "(can wait for approval: answers 202 while it waits)".

## Found along the way

The other parts of items 156, 165 and 175 were checked against the code. Some were already done in earlier batches and are not ticked yet:

- the `<textarea>` `pattern` (156): it has none now;
- the testing chapter's "slice 46h" and "known defect" (156): gone;
- "What works today" linking into working notes (165): now introduced as the project's own lists.

They are ticked with the next documentation batch.

## Tested

- `serve_actions::the_start_up_list_says_what_can_wait_for_approval` (new): an action with an approval is marked and the approval addresses are listed; a program with none lists no approval addresses and no mark.
- `serve_smoke`'s banner test, updated for the new words: its "not marked" check now looks for the new words, so it still means something.
- `serve_actions` and `serve_smoke`: 54 passed.
- Not tested: the new test against the old code. It cannot pass there: the old list marked no action and listed the approval addresses always.
