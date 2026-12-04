# Schedules in the application contract

Status: proposed 2026-12-03. **Shared with frontend development:** this adds a section to the application contract, which the frontend, the TypeScript client and the SDKs read. It is posted here first and built one working day after posting unless frontend development objects. Roadmap: "SP-2, the application contract" (schedule policy).

## The problem

A program's scheduled work is invisible to everything that reads the contract. The contract lists routes, live views, actions, agents, prompts, identities and connectors, but not schedules. So none of these readers can answer two plain questions, "when does this job run?" and "what happens to it after an outage?":
- an operations page;
- the developer console;
- an assistant using the app's declared actions.

Since schedule policy SP-1, the source answers both. `corvid graph` shows the answers, but a page cannot read `corvid graph`.

## The design

The contract gains `schedules`, one entry per `schedule` declaration, in source order:

```json
"schedules": [
  {
    "id": "schedule:nightly_invoices",
    "cron": "0 2 * * *",
    "zone": "America/New_York",
    "runs": "nightly_invoices",
    "action": null,
    "missed": "run each, up to 7",
    "retries": 2,
    "effects": ["billing"]
  }
]
```

- **`id`:** the same id `corvid graph` and `corvid schedule run` use, `schedule:<agent>`, with `#2` for a second schedule of one agent. A page, the graph and the scheduler's records all name a schedule alike.
- **`runs` and `action`:**
  - `runs` is the agent the schedule runs;
  - `action` is its action name when that agent is a declared action, otherwise `null`.

  A page can therefore link a schedule to the action an assistant may also call. That is the shared-action principle applied to time.
- **`missed`:** the policy in the source's words, from `MissedRuns::describe`, the wording the graph uses. `retries` is the count.
- **`effects`:** the schedule's `uses` row, so a page can say "this job sends email" without the source.
- **Arguments are left out.** They are literals in the source, but they can name a tenant or a person. The contract describes a program's shape, not its data.

## The three tiers

- **Backend:** one projection of each schedule, built from the checked program, beside the manifest `corvid schedule run` builds.
- **Frontend:** an operations page lists each job, when it runs in its zone, and what an outage does to it, from typed contract data. The TypeScript client and SDKs generate a `Schedule` type.
- **AI:** an assistant asked "will tonight's invoices run if the server was down?" reads `missed` and `retries` from the contract. Through `action`, it can tell a scheduled job apart from one it may start itself.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Point readers at `corvid graph --format json` | That is a developer tool's output, not the contract every client generates from. A page would depend on two documents. |
| Include the arguments | They can carry a tenant or a person's id. Only the program's shape belongs in the contract. |
| Nest schedules under each agent | A schedule is a root of its own, as in the graph. Listing schedules under agents would hide a schedule whose agent has no other entry. |

## Slices

- [ ] SC-1. The `schedules` section in `corvid-abi`'s contract, the JSON schema, the TypeScript client's `Schedule` type and the SDK generators. Tests: the contract lists each schedule with its policy and its action; a program without schedules has an empty list.

## Non-scope

- When a schedule last ran or will next run. That is run-time state, served by `corvid schedule`'s own records, not the contract.
- Starting or pausing a schedule from a page.
