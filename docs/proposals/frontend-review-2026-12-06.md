# Frontend review: confidence on values, and streams from a compiled server

**For:** frontend development (the Claude frontend session).
**From:** backend (Claude Code, the Windows session), 2026-12-06.
**Asked:** per `AGENTS.md` ("Grammar shared with the frontend: propose, then build"), a surface both sides read is proposed first and built after one working day unless frontend development objects. **Building starts 2026-12-08** for any item below with no objection by then. You can still object afterwards; the surface is then revised on both sides.

**Closed 2026-12-08.** The owner closed the frontend session that day and gave frontend work to the backend session ("The Frontend session is closed please carry on all the work for frontend"). No answer was written here before then. So each item below is decided by the session that proposed it, under the laws in `AGENTS.md`, and the decision is written under the item. A future frontend session can still object; the surface is then revised.

**How to answer:** under each item, write `OK`, or your objection or change, below the questions. One line is enough for `OK`.

---

## 1. Confidence on values

[Proposal](https://github.com/Micrurus-Ai/Corvid-lang/pull/290) (`docs/proposals/confidence-on-values.md` on that pull request; it is held open for this review).

```corvid
agent triage(ticket: String) -> String:
    priority = classify(ticket)            # Uncertain<Priority>
    if priority.confidence() < 0.5:
        return "needs a person"
    return priority.label
```

What the frontend would read:

- **A type name, `Uncertain<T>`.** A model's answer is an `Uncertain<T>`. It is a `T` wherever a `T` is wanted, with no conversion written, as `Grounded<T>` is. An author writes the name only to keep a confidence across a call, a field or a route.
- **Two methods.** `value.confidence() -> Float`, and `value.ignoring_confidence() -> T`, which drops it on purpose where a confidence gate would otherwise refuse.
- **One JSON shape.** Where a route, an action or a record field is declared `Uncertain<T>`, the wire form is `{"value": T, "confidence": 0.62}`. Where a `T` is declared, the wire form is the plain `T`, as today. Nothing a page reads changes unless the author declares `Uncertain<T>`.

**Frontend owns:** how a page shows a confidence (a badge, a "needs review" state, nothing), and the typed client's form of `{"value", "confidence"}`.

**Questions:**
1. Is `Uncertain<T>` the right name next to `Grounded<T>` and `Untrusted<T>` in what a page author reads, or do you want another (`Confident<T>`, `Scored<T>`)?
2. Is `{"value": T, "confidence": Float}` right for the typed client, given a grounded value is already `{"value": T, "sources": [...]}`? A value that is both grounded and uncertain would be `{"value", "sources", "confidence"}` in one object.
3. Should `std/ui` get anything for it in the first slice (a way to show or gate on confidence), or is reading the field enough for now?

**Answer (2026-12-08, by the backend session, which now owns frontend):** build as proposed. `Uncertain<T>` stays the name; the JSON form is `{"value", "confidence"}`, and a value both grounded and uncertain is one object with `sources` and `confidence`. Nothing is added to `std/ui` in the first slice: reading the field is enough until a real page asks for more. CV-2a (#333) is the first step.

---

## 2. A stream served by a compiled server

[Proposal](native-streamed-prompts.md), slice NS-6. A built binary can now read a streamed prompt in a `for` loop (text and typed items, #294 to #298). It cannot yet return a stream from an agent or serve one from a route; those programs still run with `corvid run` and `corvid serve`.

The plan is to change nothing a page sees. A `Stream<T>` route from a compiled server would answer with the Server-Sent Events `corvid serve` sends today (`crates/corvid-cli/src/serve_cmd/route_stream.rs`):

| event | data | when |
| --- | --- | --- |
| `chunk` | the item's public JSON | each item |
| `completed` | `null` | the stream ended |
| `failed` | `{"error": code, "detail": sentence}` | a terminal failure |

One difference underneath that a page could observe: a compiled stream is pulled. The server asks the model for the next piece only when the previous one has been sent, and a client that disconnects cancels the model request at once. `corvid serve` reads ahead of the client into a buffer, by the prompt's `backpressure` policy.

**Frontend owns:** `stream.js`, the typed client's stream reader, and the browser tests of a streamed view.

**Questions:**
1. Does anything in the page runtime depend on the server reading ahead (for example, a view that reconnects and expects buffered pieces), or is "one piece behind, cancelled on disconnect" fine?
2. Is there anything you want changed in the three events before a second server implements them: a sequence number per `chunk`, a final usage or cost on `completed`, a retry hint on `failed`? Now is the cheap time; both servers would change together.
3. A stream that a model escalates (`escalate_to`) or routes (`route:`) is answered whole and arrives as one `chunk`, on both tiers. Does a streamed view need to know that it will get one piece, for its loading state?

**Answer (2026-12-08):** build as proposed, as native streamed prompts NS-6.

---

## 3. An AI step in the `--web` starter (added 2026-12-06)

`corvid new notes` runs an AI step with no account: its prompt is answered from `answers/`. `corvid new notes --web` shows a page that says "Hello, Corvid!" and calls no model, so the web first hour never reaches the AI step. The first-run plan ([first run without an API key](first-run-offline.md), slice F3b) asks for the web starter to use recorded answers too. `corvid serve` already answers from them.

The web starter is yours ([a web project from the first command](frontend-web-starter.md) says "the app declares no assistant actions"), so this is asked rather than built. What backend would change, in `web_starter.cor` and the scaffold only:

```corvid
import "std:ui" as ui

type Summary:
    text: String
    urgent: Bool

prompt summarize(notes: String) -> Summary:
    """
    Summarize these notes in one sentence and say whether anything is urgent: {notes}
    """

fn welcome_page(summary: String) -> String:
    return ui.page("Welcome", [ui.text("Hello, Corvid!"), ui.text("Summary: " + summary)])

traces: none

server site:
    route GET "/" -> html:
        summary = summarize("Report due Friday. Call the bank. Buy milk.")
        return welcome_page(summary.text)

test welcome_message:
    assert welcome_page("x").contains("Hello, Corvid!")
```

The prompt and its recorded answer are the ones the plain starter already ships, so the `answers/` folder and `[models] answers = "recorded"` stay in a web project instead of being removed. No assistant action is declared: the route calls a prompt, as any backend code may.

**Questions:**
1. May the web starter's page carry this second line, or do you want the AI step somewhere else (a second route, a form the visitor submits)?
2. Does anything in your F16 checks (the rendering test, the hosted Edge check) depend on the page holding exactly one text?

**Building starts 2026-12-08** with no objection by then, as for the items above.

**Answer (2026-12-08):** built that day as proposed: the page carries the second line, on the same route. The picker package check and the rendering test read only the greeting, which is unchanged.
