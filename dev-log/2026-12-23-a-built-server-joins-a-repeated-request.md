# A built server joins a repeated request

Readiness item 304.

## What was wrong

`corvid serve` names each request that waits for approval: its route or action, its person and its input. The same request sent again while the first waits joins that approval and is marked asked again. A built server's runner named nothing, so the same request sent twice became two approvals, and a held upload was kept twice.

## What changed

- `corvid_runtime::queue_approver::request_identity(label, person, input)` is the one function that names a request. Serve's `run_route.rs` now calls it instead of building the text itself. Desktop agreed to the move.
- The built runner names its request with the same function, from the arguments it holds. An upload is named by its recording form (`kept_uploads::recording_form`, the form a held upload is written in), never its bytes.
- A runner whose request joined an approval already waiting does not hold it again, as serve does not. The waiting request keeps its file and its last failure, and the new request's file is never kept.

## Decisions

- **The identity text never changes.** Approvals written by earlier releases store it, and a request sent after an upgrade must still join them. A unit test pins the exact text for a known request. Keys are always sorted: the workspace vendors llguidance so that serde_json's `preserve_order` is never on.
- **Each server names its arguments in its own encoding.** Serve uses `value_to_json`, the native runner uses public JSON. A request is joined within the server that queued it. Joining across the two servers in a shared data directory holds only where the two encodings agree, and nothing tests that yet.

## Tested

- The pinned identity test, and the corvid-runtime library tests (974).
- `a_request_asked_twice_waits_once` now runs on corvid serve and on a built server. It covers a join, a different input, a different person, and asking again after a decision.
- `the_same_file_sent_again_joins_the_waiting_approval_and_is_kept_once` (built server).
- The other upload-approval tests, several_approvals_in_one_request, a_route_and_an_approval_refuse_alike and declared_approval_risk. The workspace check with all targets is clean.

## Not tested

- A request queued by one server and repeated to the other in a shared data directory.
