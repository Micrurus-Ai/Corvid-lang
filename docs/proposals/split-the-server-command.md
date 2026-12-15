# Split the server command into one file per responsibility

`crates/corvid-cli/src/serve_cmd.rs` is 3,285 lines and holds several unrelated things: starting the server, deciding who a caller is, running a route, the approval endpoints, and a walk over a program looking for `approve`. They share only `ServeState`. That fails the file responsibility rule (unrelated top-level concepts in one file), and it has a practical cost: every change to the server edits the same file, so two open pull requests that touch the server conflict. Two did on 2026-12-15.

This is a refactor. It moves code and changes no behaviour.

## What moves where

Each line is one extraction and one commit, in this order: leaves first, so each commit compiles on its own. All new files are in `crates/corvid-cli/src/serve_cmd/`.

| # | New file | What it holds | Moved from `serve_cmd.rs` |
|---|---|---|---|
| 1 | `plain_answers.rs` | The JSON answers every part of the server gives for a refused or failed request | `no_route`, `bad_request`, `invalid_body`, `internal_error`, `auth_error`, `holding_rules` |
| 2 | `approve_reach.rs` | Whether an agent can reach an `approve`, used for the start-up listing and for held routes | `agent_body_contains_approve`, `agent_reaches_approve`, `block_reaches_approve`, `stmt_reaches_approve`, `expr_reaches_approve`, `approval_gated`, `held_entry_point` |
| 3 | `durable_settings.rs` | What a program with durable actions must declare to be served | `durable_run_settings`, `DurableSettings`, `declared_once` |
| 4 | `route_table.rs` | A program's routes as the server registers them | `RouteMeta`, `RouteUploadPolicy`, `http_routes`, `corvid_route_to_axum_path`, `bind_path`, `method_filter` |
| 5 | `caller.rs` | Who is calling, and whether the route's policy lets them | `stub_actor_value`, `EnforcedRouteActor`, `enforce_route_policy`, `authorized_caller`, `enforced_actor`, `refused_by_policy`, `enforce_grant`, `authorize_stored_actor`, `authenticated_actor_value`, `cookie_value` |
| 6 | `upload_body.rs` | Reading a multipart upload into a route's input | `RouteRequestBody`, `parse_multipart_upload`, `write_held` |
| 7 | `reply.rs` | Turning what a route returned, or how it failed, into the HTTP answer | `ReplyEncoding`, `reply_encoding`, `approved_answer`, `finish`, `failure_response`, `approval_queued_id`, `is_approval_denied`, `capture_pending_invocation_if_queued` |
| 8 | `approval_endpoints.rs` | Listing, reading, approving and declining a held request | `APPROVALS_DECIDE_PERMISSION`, `enforce_approval_reviewer`, `enforce_approval_read`, `list_approvals`, `approve_approval`, `approve_decision`, `approval_no_longer_as_shown`, `decision_in_progress`, `deny_approval`, `deny_decision`, `refuse_before_running`, `reviewer_context`, `get_approval`, `approval_runtime` |
| 9 | `run_route.rs` | One request through one route | `run_route`, `request_runtime`, `with_run_header` |
| 10 | `serve_state.rs` | What every handler shares | `ServeState` |

What stays in `serve_cmd.rs` is the facade: the module list, `cmd_serve` (compile the program, refuse to start where a declaration is missing, register the routes, listen), the request log, the shutdown signal, the two small endpoints that serve the contract and the OpenAPI document, and the three helpers other commands call (`approval_store_in`, `serve_data_dir`, `declared_identity`).

`cmd_serve` itself is about 900 lines. It is one responsibility (starting the server), so it stays whole in this pass. Whether its refuse-to-start checks should become their own file is looked at once the rest is out and it can be read on its own; if so, that is one more commit of the same kind.

The inline tests move with what they test. A test of a moved function goes to that function's new file in the same commit.

## Rules for each commit

- Code is moved as it is. No renames, no rewording of comments, no fixes. Visibility widens only as far as needed (`pub(super)`), and `serve_cmd.rs` imports each moved name so every caller reads the same.
- `cargo check --workspace` after each commit.
- A weakness noticed on the way is written down and fixed afterwards in a commit of its own, never inside a move.
- Commit message: `refactor(corvid-cli): extract <responsibility> from serve_cmd.rs`.

## The gate, once, before pushing

`cargo check --workspace`; the server's tests (`cargo nextest run -p corvid-cli` for the `serve_*` test files and the library tests); `corvid verify --corpus tests/corpus`, which must exit `1` only on the two deliberate fixtures; and the three recordings of the launch gates, because they drive the real server.

## When

After the open changes that edit `serve_cmd.rs` have merged (the saved-form redirect and the board's wording). Moving code under an open change would put that change in conflict with every line it touched.

## Using all three tiers

Nothing a program can do changes, so there is nothing new for the frontend or an assistant. The gain is for the people and sessions changing the server: a change to approvals and a change to uploads no longer edit the same file.

## Not in scope

- Any change to behaviour, names or error wording.
- Splitting `cmd_serve`.
- The JavaScript and CSS files beside the server, which are already one file each.
