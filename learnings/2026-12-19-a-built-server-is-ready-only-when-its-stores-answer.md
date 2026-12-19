# A built server is ready only when its stores answer

`GET /readyz` on a server built with `corvid build --target=server` now answers as it does under `corvid serve`. It answers an empty 200 while the approval queue, and the sign-in store when the program signs people in, can be read. When either cannot, it answers 503 with `{"error":"not_ready"}` and writes the reason to its log, so a load balancer stops sending it requests it would fail. Before, a built server answered 200 whatever its stores said.

`/healthz` still says only that the process is up.
