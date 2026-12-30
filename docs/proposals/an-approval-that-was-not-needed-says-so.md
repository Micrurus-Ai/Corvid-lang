# An approval that was not needed says so

**Status:** built 2026-12-28, on `corvid serve` and a built server. Issue #1542, found by an AI tester on the nightly of 2026-12-28.

**Owner's approval:** asked for on the pull request. This changes a word a correct program reads, which [what may change](../stability.md) calls a change of meaning, and that page gives such a change to the owner.

## The problem

Approving a request runs it again from its start. If it then ends without reaching its `approve`, its work is done and nothing was approved. The reviewer is told so:

```text
POST /__approvals/ap_2/approve (reviewer)
  -> 200 {"status": "not_needed", "result": "There is no such loan",
          "detail": "the request ran without asking for `MarkLost(1)`, so nothing was approved"}
```

The person who asked was told something else:

```text
GET /__approvals/ap_2 (requester)
  -> 200 {"action": "MarkLost", "status": "denied", "ran": "yes", "result": "There is no such loan"}
```

Nobody denied it, and it ran. A program that reads `status` reports a refusal that did not happen. The record of the call said the review was still waiting, though the call had run. `corvid approvals explain` said "Denied ... refused by tom".

The cause: the approval queue had no status for this ending. It stored `denied` with a reason, and `ran` was added later to tell the three endings stored as `denied` apart.

## The design

The queue stores this ending as what it is: **`not_needed`**. It is written in one place, when the decision is recorded (`BegunDecision::close_as_not_needed`), which both servers call. Every reader then reads the stored word.

```text
GET /__approvals/ap_2 (requester)
  -> 200 {"action": "MarkLost", "status": "not_needed", "ran": "yes",
          "detail": "This ran without needing approval, so nobody approved or denied it.",
          "result": "There is no such loan"}
```

| Who reads | Before | Now |
| --- | --- | --- |
| The person who asked, `GET /__approvals/<id>` | `status: "denied"`, `ran: "yes"` | `status: "not_needed"`, `ran: "yes"`, `detail` |
| A reviewer, `GET /__approvals/<id>` | `status: "denied"`, `ran: "yes"` | `status: "not_needed"`, `ran: "yes"`, `detail` |
| The page a person opens from **See where it stands** | "Done. Mark lost has run. It turned out not to need approval, so there is no need to send it again." | the same words |
| A second decision, `POST /__approvals/<id>/approve` or `/deny` | `409 approval_already_decided`, `status: "denied"`; a browser was shown the code `approval_already_decided` | `status: "not_needed"`, and a `detail` in words, which is what a browser is shown |
| The record of the call, `GET /__activity` | review `pending`, though the call had run | review `not_needed`, with who pressed Approve; the activity page says "Not needed" |
| `corvid approvals explain` | "Denied ... refused by tom" | "Not needed ... ran without reaching its approval" |
| The audit trail | event `denied`, with the reason | event `not_needed`, with the same reason |

Only this ending changes. A reviewer's no is `denied` and `ran: "no"`. A decision a server stopped in the middle of is still closed as `denied` with `ran: "unknown"`: nobody knows whether it ran, so there is no truer word for it, and `ran` stays for that case.

`409 approval_already_decided` now carries a `detail` for every status, not only this one, because a reviewer's browser shows it: "This request was already approved."

## Stability

Read against [what may change, and how you will be told](../stability.md).

1. **A word a program reads changed.** "Output meant for programs keeps its field names; fields may be added": no field is renamed or removed, and `detail` is added. But `status` now holds a word it never held, where it held `denied`. A program that waited for `approved`, `denied` or `expired` and read `denied` as "refused" now meets `not_needed`. That is "a change to what a correct program does", which is never silent: it has its own entry under **What changed meaning** in the [release record](../releases/next-an-approval-that-was-not-needed-says-so.md), with what it was, what it is and what to do. It comes without a release of warning, as the other changes of 0.2.7 under that heading do: Corvid is before 1.0, and the old word told a person their request was refused when it ran.
2. **The repository's own programs.** No example, recipe or reference application reads an approval's status in this case. The tests that held the old word (`serve_approval_as_shown.rs`, `browser_answers`, `whether_it_ran`) are changed with it.
3. **The approvals table.** "A release reads the databases every earlier release wrote." The `status` column is plain text with no list of allowed values, so no table changes shape and nothing is migrated: a queue written by an earlier release opens and reads as before. A test opens one with a row written the old way.
4. **Rows already stored as `denied` for this ending stay `denied`.** They are not rewritten. The audit trail is a record of what was written at the time, and rewriting a status would leave a `denied` event pointing at a row that says otherwise. Such a row still reads `ran: "yes"`, and its page still says "Done ... has run", from the reason stored with it, as since 0.2.6.
5. **An older server does not know the new word.** Servers that share a data directory should run the same release. An older one reads a `not_needed` row as not having run.
6. **`corvid approvals list --status denied`** no longer lists these; `--status not_needed` does.

## Alternatives considered

- **Keep storing `denied` and translate it when read.** Every reader would need the translation: two JSON views, the page, the refusal, the activity record, the command line, and whatever reads the queue next. One that forgot would say `denied` again, which is how this fault came about. One written word needs no reader to remember.
- **Rewrite old rows to `not_needed` when the store opens.** It would make old and new rows read alike, at the cost of changing a stored audit record. Not done; see point 4 above.
- **A status for the interrupted decision too** (`interrupted`). A different fault with a different answer (`ran: "unknown"`), and not what was reported. Not added: one new word, for the one ending that had the wrong one.
- **Drop `ran`.** It is still the only thing that tells an interrupted decision from a refusal, and programs read it.

## Using all three tiers

- **Backend:** one stored word, written once, where both servers record a decision.
- **Interface:** the page a person is sent to already said it in words; the page a reviewer's browser gets for a request that is already decided now does too.
- **AI:** an assistant whose action was held reads the same address, and no longer reads that it was refused.

## Slices

One slice: the stored status, its readers, the tests on both servers, and the pages.

## Out of scope

- What a reviewer's page calls a request (`MarkLost(1)`): words the author declares, after the launch.
- A generated client: it types the `202` receipt (`CorvidApprovalPending`) and not the approval's status, so it needs nothing.
