### A mock for a streaming prompt yields its items (market readiness item 11)

**Why.** A program with a streaming prompt, `prompt review(code: String) -> Stream<Finding>`, could not be tested without a provider. Its mock could not `yield`, and the checker said "yield is only allowed inside agent bodies". So the most natural mock for a streaming prompt was refused, and nothing else could make the stream it returns. The Desktop session found this as item 11 of `docs/launch/market-readiness.md` and passed it here, because the stream producer code is this session's.

**What changed.**

- **Checker** (`check_mock`). A mock whose declared return is a `Stream` may `yield`. The same rules apply as for a streaming agent: each yielded value must fit the item type, and `yield` in a mock that returns anything else is still refused. The message now reads "`yield` is only allowed inside an agent or a mock that returns a `Stream`", with a matching hint.
- **Interpreter.**
  - The body of a streaming agent ran as its stream's producer in `spawn_stream_agent`. That code moved, unchanged in behavior, into `spawn_stream_body(body, cost_budget, span)`.
  - `eval_mock_body` calls it for a mock that returns a `Stream`, so a mock's items are sent as they are yielded, and a reader that stops early drops the producer.
  - The body runs inside every budget open at the call (`budgets_for_callee`). What it spends is folded into the caller as a streaming agent's spend is (`opened_streams`), so a mock that calls a costed tool cannot escape an `@budget`.
- **Native.** Nothing changes: mocks run only under `corvid test`, on the interpreter.

**Design.** One producer for every body that yields, rather than a second copy for mocks, so the rules for `return` of another stream, errors, budgets and early stops are the same for an agent and a mock. A mock takes no `@budget` of its own, so it passes none.

**Three tiers.** AI: a streaming prompt's callers can be tested offline, item by item, with a stop partway. Backend: an agent that reads a stream is tested through the same `for` loop it uses in production. Frontend: a route serving the stream can be tested with predictable items.

**Proof.**
- `corvid-types` tests:
  - a streaming prompt's mock that yields checks clean;
  - `yield` in a mock returning `String` is refused;
  - a yielded value of the wrong type is refused.
- `corvid-driver` `test_runner`: `corvid test` reads a mocked review item by item, and an agent stops reading after two items.
