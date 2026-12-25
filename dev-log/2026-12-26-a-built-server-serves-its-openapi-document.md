# A built server serves its OpenAPI document

Readiness item 342. `corvid serve` answers `GET /openapi.json`; the server `corvid build --target=server` makes answered it with its fallback.

## What changed

- The build makes the document from the program's contract with `corvid_abi::openapi::emit_openapi`, the function `corvid serve` uses, and embeds it in the generated server (`OPENAPI_JSON` in `build/server_render.rs`).
- The built server answers `GET /openapi.json` with it, as `application/json`, beside `/healthz`, `/readyz` and `/metrics`. As under `corvid serve`, the address is the server's own, ahead of the program's routes.

## Found

- **348:** a built server does not serve the Application Contract at `/.well-known/corvid` either. `corvid serve` prices its contract by the live runtime and stamps it with its start time, so the two would differ today; filed with what deciding that needs.

## Tested

- `a_built_server_serves_its_openapi_document`: both servers answer `/openapi.json` with `200`, `application/json` and the same document, for a program with a typed path, a typed body and a record type. Before the change the built server's answer differed.
- `corvid-driver --lib` (315), `a_built_server_starts_as_corvid_serve_does`, `a_media_answer_is_sent_alike_on_both_servers`.

## Not tested

- A program that declares its own `GET /openapi.json` route: both servers answer with the document ahead of it, read in the code of each and not run.
