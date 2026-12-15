### The server command is one file per responsibility

**Why.** `crates/corvid-cli/src/serve_cmd.rs` was 3,293 lines holding several unrelated things that shared only `ServeState`. The owner asked about it and said to split it (2026-12-15). Besides the rule, it had a cost: two open pull requests that both touched the server conflicted in it that day.

**What this change does.** Ten extractions, one commit each, following [the plan](../docs/proposals/split-the-server-command.md). The facade is now 1,224 lines: the module list, `cmd_serve`, the request log, the shutdown signal, the contract and OpenAPI endpoints.

| New file in `serve_cmd/` | Holds | Lines |
|---|---|---|
| `plain_answers.rs` | the JSON answers for a refused or failed request | 81 |
| `approve_reach.rs` | whether an agent can reach an `approve` | 174 |
| `durable_settings.rs` | what a program with durable actions must declare | 80 |
| `route_table.rs` | a program's routes as the server registers them | 140 |
| `caller.rs` | who is calling, and whether the route's policy lets them | 187 |
| `upload_body.rs` | reading a multipart upload | 171 |
| `reply.rs` | the HTTP answer to what a route returned | 214 |
| `approval_endpoints.rs` | listing, reading, approving and declining a held request | 796 |
| `run_route.rs` | one request through one route | 280 |
| `serve_state.rs` | what every handler shares | 93 |

**No behaviour changed.** Items were cut by a script, byte for byte. Comparing every line removed with every line added across the ten commits, the only differences are `pub(super)`, module docs, and `use` and `mod` lines.

**Where it differs from the plan, and why.**
- `held_entry_point` is with the approval endpoints, not the walk for `approve`: it looks a held request up in the server's state; it does not walk a program.
- `approval_runtime` is with running a route: its one caller is there and it is not an endpoint.
- `epoch_ms` stays in the facade: ten modules use it.
- Five tests left in the facade's test module test `crate::request_text`, not the server. They were not moved, because moving them is not part of this split.

**Found while doing this, and not fixed here** (a move stays a move). They are items 145 to 147 of the readiness list:
1. The approval reviewer check has its own copy of the session and CSRF steps, with the cookie and header names written out, while routes use `route_policy`'s. Two copies of an access check can drift.
2. `auth_error` builds its JSON by formatting a string, with no escaping. Today's callers pass fixed text.
3. The approval endpoints put the queue's own error text in the response, where route failures go through `public_failure` to keep internal text out.
4. `epoch_ms` answers 0 when the clock cannot be read, feeding session and expiry checks.
5. A failure to write the audit record of an approval decision is discarded.
6. Nine doc comments are attached to the wrong item (each was above the item that used to follow it), and one on `stub_actor_value` is out of date.
7. `approve_decision` is about 250 lines; `cmd_serve` about 900.
8. Docs that name `serve_cmd.rs` as where something lives: `serve_approval.rs`'s module docs, and two lines of the invention catalog and proof matrix.
9. AGENTS.md says `corvid verify --corpus tests/corpus` exits `1` "only on the two deliberate fixtures"; the corpus has one, `should_fail/tier_disagree.cor`.

**Using all three tiers.** Nothing a program can do changes. The gain is for whoever changes the server next: a change to approvals and a change to uploads no longer edit the same file.

**Tested.** `cargo check --workspace` with no warnings; the server's tests (587 of 587 across 26 test binaries); `corvid verify --corpus tests/corpus` exits 1 on the one deliberate fixture; and against the built tool, the five checks that drive the real server: actions against screenshots (scripted), the board in a browser, the reading list, the recording of the board and the film's frames.

**Not tested locally.** The other 120 test binaries of `corvid-cli`, which CI runs.
