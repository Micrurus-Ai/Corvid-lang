# Use Corvid with Python, TypeScript and AI assistants

A Corvid app can call code and tools written in other languages, and programs in other languages can use the app. This page shows each way, and where to read more. The [market watchlist](../../examples/market_watchlist/README.md) example does all of it in one small app.

| You want to | Use |
| --- | --- |
| Call Python from Corvid | [`import python`](#call-python) |
| Call a tool that speaks MCP, the Model Context Protocol | [`corvid add mcp`](#call-an-outside-tool) |
| Use your app from a Python script | [a generated Python client](#use-your-app-from-python) |
| Use your app from TypeScript | [a generated TypeScript client](#use-your-app-from-typescript) |
| Let an AI assistant use your app | [`assistants:` on an action](#let-an-assistant-use-your-app) |
| Call Corvid from C or Rust | [Calling Corvid from C or Rust](ffi-c-rust.md) |

## Call Python

Name the function and its types, and call it like any other:

```corvid interp
import python "math" as numbers effects: pure:
    fn gcd(left: Int, right: Int) -> Int

agent main() -> Int:
    return numbers.gcd(18, 12)
```

Write a path, such as `"./python/crunch"`, for a Python file of your own. Corvid checks what Python returns against the type you declared. Declare `Result<T, String>` for a function that can fail, and its exception is an `Err`. [Calling Python](ffi-python.md) has the rest.

This runs under `corvid run` and `corvid serve`, and in a built program or built server, with the same answers. A build asks which Python to open: `corvid.toml` says so under `[python]`, and the build names the line to write when it is missing.

## Call an outside tool

```sh
corvid add mcp prices --cmd python --cmd tools/price_server.py
```

This asks the tool what it can do, and writes a typed function for each thing in `src/mcp/prices.cor`. Import that file and call them.

Corvid does not trust an outside tool until you say so: a person must approve each call, and `corvid serve` refuses the call in an action that has no `@approval`. Add `--trusted` for a tool you do trust. [Skills, MCP and connectors](capabilities.md) has the rest.

## Use your app from Python

```sh
corvid generate sdk --language python --out clients
```

This writes `clients/models.py`, with a class for each type and a method for each action. It needs nothing but Python. mypy and pyright can check the code that uses it.

Give the script a grant, so it can call only the actions a person chose, until the grant ends or they revoke it:

```python
import os
from models import CorvidClient

client = CorvidClient("https://app.example", grant=os.environ["APP_GRANT"])
```

A signed-in person makes the grant with [`POST /__delegations`](auth.md#an-assistant-acting-for-a-person), for actions offered to assistants. The same rules hold as for an assistant:

- An action the grant names at `allow` runs, if its own line says `assistants: allow` too.
- An action at `confirm` is refused with `403`, because it waits for the person and this client cannot wait for them yet. An assistant can ask for it at `/mcp`.
- Any other action is refused.

A grant covers actions, not routes: the client calls a route as someone who is not signed in. It sends the token only to an `https://` address, or to your own computer.

With `session=` and `csrf=` in place of `grant=`, the script acts as a signed-in person and can do everything they can.

## Use your app from TypeScript

```sh
corvid contract ts-client --out clients/generated
```

This writes `types.ts` and `api.ts`. They import `@corvid-lang/client`, which is **not on npm yet**. Build it in a copy of the Corvid repository, then install its folder in your project:

```sh
(cd /path/to/Corvid-lang/sdk/typescript/client && npm ci && npm run build)
npm install --install-links /path/to/Corvid-lang/sdk/typescript/client
```

An action that returns `Err` reaches TypeScript as that `Err`, typed, so the call reads `if ("err" in answer) ...`, and reaches Python as the `Err` value. Any other refusal is thrown, as a `CorvidError` in TypeScript and a `CorvidHTTPError` in Python. [A route or an action that returns an error](../book/12-errors.md#a-route-or-an-action-that-returns-an-error) says what the server answers and what each client reads.

Both errors have `code`, the server's own name for the refusal, such as `not_granted`. Two of them answer a call sent again with the same `Idempotency-Key`. `retry_in_progress` means the first call still runs: wait, then retry with the same key. `call_stopped_part_way` means the first call stopped before it answered and may have done part of its work: tell the person so, look at what it did, and only then send the call again with a new key. [Retrying a call safely](../reference/action-runs.md#retrying-a-call-safely) has the details.

If your server says `retries answered for:`, you can send a call again without doing the work twice. Give the call a key, and the same key when you send it again:

```ts
const retryKey = crypto.randomUUID();
await api.buy(ticket, { retryKey });
```

```python
key = str(uuid.uuid4())
client.buy(ticket, retry_key=key)
```

The action runs once, and both calls get its answer. Make a new key for each thing the person asks for. An action that needs no sign-in, or that answers a stream, takes no key, so its method has no place for one.

An action does not take a file yet, so an action that needs one has no method in either client, and the command that writes the client names it. Take the file in a route, with `body Upload<Format>`; the route can call the action.

A parameter whose name is a word of TypeScript gets an underscore: `new` is written `new_` in the call, as `class` is `class_` in Python. So does an action named as a method the client already has, such as `client`. What is sent keeps the name in your program. A record keeps its name in `types.ts`, even `Page` or `Promise`; only one named as a type of TypeScript's own, such as `string`, is written `string_`.

## Let an assistant use your app

One line on an action offers it to assistants:

- `assistants: allow "Summarize a company's prices."` lets it run at once.
- `assistants: confirm "Start watching a company."` makes it wait until the person says yes.

An action without the line is never shown to an assistant. The app then answers MCP at `/mcp`, and a person gives an assistant a grant that names what it may do and for how long. [Sign-in and approvals](auth.md#an-assistant-acting-for-a-person) shows how.

Put `ui.activity_history("What was done")` on a page, and people see what each assistant did for them, what it cost and the reason it gave.

## Keep every language in step

A generated client is a copy of your app's types, so write it again whenever they change. Then each language's checker names the lines that no longer fit. The example's [`check_clients.py`](../../examples/market_watchlist/check_clients.py) does this in one command, which you can put in your build.
