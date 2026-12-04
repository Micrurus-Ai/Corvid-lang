# 2026-12-01: "Overnight AI Work, Paid For Once" ships its public proof (B8, DR-4)

**What shipped.** The invention shipping contract for batch requests and durable action runs:
- `corvid tour --topic batch-requests`: a model with batch prices, a `with batch` prompt and an overnight agent, played in the REPL by `tour_plays`;
- the README invention-table row;
- the catalog entry "Overnight AI Work, Paid For Once";
- the `inventions.md` proof row, linking every test that proves it.

**Decisions.**
- One invention, not two. The job journal, the waiting state, `with batch` and durable runs are the parts of one capability: AI work that waits for hours, is paid for once, and shows a person and an assistant where it is.
- The tour's demo is an agent, not an action. An action would need an identity block, which hides the one word the topic is about. The catalog entry names the action path, and `serve_durable_runs` proves it.

**Closed on the roadmap.** B7 (batch requests) and B8 (docs, tour, invention entry). The filed widenings stay open:
- native batch prompts;
- batch prompts that call functions;
- several durable runs at once;
- retrying a failed durable run;
- journaled usage left out of spending totals;
- moving the serve tests onto one shared helper.
