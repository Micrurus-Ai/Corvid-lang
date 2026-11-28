# F18 application trials

## Acceptance report, 2026-11-28

**Outcome: three automated application trials passed. The owner waived the independent component trial on 2026-11-28 because no independent developer was available.** The integrated Windows and Edge run exercised all three applications against revision `58c9f033`. [Integrated run](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/46050207374)

| Application | What the user could do |
| --- | --- |
| Storefront | Open an empty or 1,000-entry catalog, recover from an invalid checkout quantity, and submit a valid order. |
| Sketchbook | Finish a 6,144-cell drawing offline, reload the page, reconnect, and synchronize the drawing. |
| Collaborative board | Open a 1,000-card board in order. After disconnecting, receive a missed edit and the next live edit while keeping focus and the selection in an unaffected row. |

The independent trial asks a different question. Can a developer choose and build a new component using only the public guide and CLI? As of this review, PR #44 contained no participant submission. Component source, commands, time to first useful result, and documentation obstacles therefore remain unmeasured for that trial. The separate Rust workspace check also reported failures in the stacked Git fixture and native shadow replay test. [Acceptance PR](https://github.com/Micrurus-Ai/Corvid-lang/pull/44) ? [Workspace check](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/46051798176/job/140684671858)

### Participant submission

A developer can complete this short record after following the trial instructions below. A blocked attempt is worth reporting.

| Field | What to record |
| --- | --- |
| Participant and prior involvement | Who performed the trial and any involvement in the feature, examples, or docs |
| Component and source | What you chose to build, its domain type and operation, and a source link or attachment |
| Setup and references | CLI version, platform, and public guide pages you used |
| Commands and outcome | Commands you actually ran, what you expected, and what happened |
| First useful result | What you first got working and elapsed time, or the last command and error if blocked |
| Help and obstacles | Any assistance received, unclear instructions, or remaining blockers |

Use the existing storefront and sketchbook as ordinary project inputs. A shopper
who enters zero for both products should see an empty-cart message and a link
back to the cart. The existing quantity refinements also define the largest
valid checkout. Exercise both bounds and recovery from a rejected submission
against the extracted web package. Pass empty and 1,000-entry lists through
the same catalog function the storefront uses. Keep prices and validation in
the project.

Start the sketchbook with an empty shared drawing. Load a nearly full 96 by 64
canvas, finish it offline, reopen it and synchronize it. Keep the existing
two-tab migration and conflict exercise in the same browser run. A temporary
HTTP fixture supplies conditional reads and writes for this editor.

## Independent component trial

An independent developer can start now. Use the [browser views learning guide](../book/19-browser-views.md), the public documentation and the standard CLI.

1. Choose a new component that you want to use. Pick its domain type and operation yourself.
2. Build it in a fresh project. Decide which state and actions an assistant may access.
3. Share your report on [the acceptance pull request](https://github.com/Micrurus-Ai/Corvid-lang/pull/44). Include the component source, CLI version, documentation pages used, commands and results, time to the first useful result, remaining blockers and any maintainer help. If you get stuck, include the last command and its output.

## Acceptance at `5299b6fd33cc4d820a21284971f6a86583038fde`

Both application checks passed on hosted Windows with Edge. F18 remains open.
[Hosted run](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/45624130574)

| Trial | Verified behavior | Scope of the trial |
| --- | --- | --- |
| Storefront | The packaged app served empty and 1,000-entry catalogs. Checkout showed the empty cart, rejected 100 notebooks with HTTP 400, then accepted 99 of each product for 56,925 cents. Edge exercised checkout at 320 and 960 CSS pixels with scripting enabled and disabled. | The large catalog links to one notebook detail screen. Checkout has two product lines. Touch checkout used Pixel 7 emulation. |
| Sketchbook | Edge opened an empty drawing, loaded 6,143 marked cells and saved the final cell offline. A service-worker reload restored all 6,144 marks and reconnect uploaded the same cells. The two-tab migration and conflict checks also passed. | The 96 by 64 canvas supports additive marks. Synchronization uses conditional HTTP requests against the trial server. |

The hosted workflow ran these commands from the repository root.

```powershell
cargo build --locked -p corvid-cli --bin corvid
$cli = (Resolve-Path target/debug/corvid.exe).Path
python -B scripts/verify_drawing_editor.py --cli $cli --channel msedge
python -B scripts/verify_storefront.py --cli $cli --channel msedge
```

## Collaborative workspace

The [board project](../../sdk/typescript/client/test/boards.cor) serves a Corvid page that subscribes to its cards. The [hosted Edge run](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/45815905898) passed on `0c080ee80f4769e190861677854f914a44319807`.

- The typed client received an empty snapshot for one board. A separate HTTP client then created 1,000 cards through the authenticated write route. Opening the board rendered every title in card order.
- On another board, the browser went offline. The HTTP client committed an edit while the browser was disconnected and another after it reconnected. Both the Corvid component and the generated TypeScript observer received both edits. The unaffected row kept its identity, input text, focus and selection.
- Removing the component unsubscribed it. The remaining observer received the next edit. Both clients used the same authenticated test identity against one SQLite-backed server.

Reproduce the [workspace check](../../scripts/verify_generated_live_client.py) from the repository root with the CLI built above.

```powershell
python -B scripts/verify_generated_live_client.py --cli $cli --channel msedge
```

## Closure decision

F08 [merged on 2026-11-27](https://github.com/Micrurus-Ai/Corvid-lang/pull/32). All three automated application trials passed together at `58c9f033a4249c037484d4bdd70581a6c0a7eddc` in the [integrated Edge run](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/46050207374). The owner accepted those automated results for F18. The independent public-docs-only trial was not performed. First-time developer usability remains unmeasured.
