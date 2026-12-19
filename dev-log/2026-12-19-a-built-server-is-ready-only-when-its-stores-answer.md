# A built server is ready only when its stores answer

From the backend roadmap item "A built server says it is ready without checking", filed from a tester's report on 0.2.6-beta.2.

`corvid serve` answers `/readyz` with an empty 200 while its approval queue, and its sign-in store when the program signs people in, answer. When either does not, it answers 503 with `{"error":"not_ready"}` and logs why. A built server answered 200 whatever its stores said, so a load balancer would send it requests it could not serve.

## How it works

- **One check.** `corvid_runtime::readiness::stores_in` opens the approval queue and, when the program signs people in, the sign-in store, each as a request opens it, and checks them with the queries serve uses (`check_readiness`). `NOT_READY` is the error word both servers write; serve now takes it from there.
- **The runner answers.** With `CORVID_READY_CHECK` set, the route runner runs that check against the data directory and exits 0, or says why and exits 1 (`ffi_bridge/ready_check_exports.rs`). The built server's `/readyz` asks it, then answers an empty 200, or 503 with serve's body and the reason in its log.
- **No data directory.** A built server whose routes read sessions does not start without one. One with nothing on disk to check is ready, unless a route holds requests for approval: then its queue has nowhere to live, and it is not ready. Serve keeps that queue in memory. Filed: the built server should refuse to start in that case, or keep the queue in memory as serve does.

## Decisions

- **The runner opens the stores for each check**, where serve checks the connections it holds. A built server keeps no connection between requests, since each request is its own runner, so opening is the check that matches what the next request will do. It costs one process for each `/readyz`.

## Tested

- `a_built_server_is_ready_only_when_its_stores_answer`: both servers, each on its own data directory. Each answers ready; each answers 503 `{"error":"not_ready"}` as `application/json` when its approval queue's file is written over, and again for its sign-in store's file; each is ready again once the file is restored. The built server's answers equal serve's. Before this change the built server answered 200 throughout.
- `readiness` unit tests (2): stores that open are ready; a file that is not a database is not, and the sign-in store is read only when the program signs people in.
- `cargo check --workspace --all-targets`.

## Not tested

- A built server with approvals and no data directory (the 503 with its reason). The branch is written but not driven by a test, and its widening is filed.
- Windows, where a file written over while serve holds it open may behave differently. The test runs on every CI platform.
