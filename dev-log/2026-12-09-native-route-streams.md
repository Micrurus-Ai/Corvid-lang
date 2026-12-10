### A built server streams a route's items (native route handlers NR-4a, NS-6c)

**Why.** A route whose handler returns `Stream<T>` is how an application shows a model's answer as it is written. `corvid serve` answers it with Server-Sent Events, and the built server refused it. NS-6c, a served stream natively, waited on native route handlers; this slice is the first half of it. The design is in the [proposal](../docs/proposals/native-route-handlers.md), "A route that serves a stream (NR-4)".

**What changed.**

- **The runner writes the events.** `corvid_route_streamed` reads the handler's stream as a compiled `for` reads it (`corvid_stream_next`), encodes each item through the item type's plan, and writes each event to standard output as an SSE frame, flushing it at once:
  - `chunk` for each item;
  - `completed` at the end;
  - `failed` when the stream stops on a failure no `try` caught.

  An item is released as soon as it is written.
- **One place for the protocol.**
  - The event names, and how a frame is written, live in `corvid_runtime::route_stream_events`. Serve's `route_stream` now takes the names from there.
  - The `handler_failed` and `unencodable_item` sentences moved to `corvid_runtime::public_failure_text`. `corvid_driver::public_failure` builds its answers from that module, so the runner, serve and the wrapper send the same words. This begins NR-4b's move of the whole mapping.
- **The wrapper passes the frames on as they come** (`stream_answer`):
  - The answer is `text/event-stream` with `no-cache`, and its body is the runner's standard output, read in pieces and never held whole. It takes one dependency, `tokio-stream`, for the body.
  - The handler timeout bounds only the wait for the first event; after that the stream runs while the client reads, as under serve.
  - A runner that ends without `completed` or `failed`, such as a trap or a crash, gets a `failed` event with `handler_failed`, and the log gets its standard error.
  - A client that leaves drops the body, and its guard stops the runner, so a model stops generating for no one.
- **`Corvid-Run` on a stream.** The runner now always announces its run when it selects the route, with an empty id when it records nothing. The wrapper can therefore wait for the announcement before answering, and the header names the run.
- **The build** lets a stream route through when its items have a native JSON form. It refuses by name a stream route whose handler can reach an `@budget`, a prompt's token limit or confidence floor, or a `try ... timeout`. Serve answers those stops with their own codes, and native code would answer them as `handler_failed`, so the build refuses rather than degrade. NR-4b, at the front of its roadmap section, lifts the refusal.

**Design.**
- The runner writes SSE itself rather than handing plain items to the wrapper, so the end and a failure travel in the stream's own protocol. The wrapper can tell a stream that ended from a runner that crashed.
- The alternatives were buffering the stream, which is not a stream, and mapping exit statuses to typed stops, which loses the budget's amount. The proposal records both.

**Three tiers.** Backend: a model's streamed answer reaches production clients from native code. Frontend: the same `chunk`, `completed` and `failed` events, so the TypeScript client's `RouteStream` reads either server. AI: an assistant reading a streamed route stops paying for generation when it stops reading.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`:
- `corvid serve` and the built server give the same event sequence for a streaming agent's items, an empty stream, and a stream that fails partway (`failed`, `handler_failed`);
- a client that leaves an endless stream stops the runner process;
- a stream route whose agent has an `@budget` is named at build with the reason and NR-4b.
