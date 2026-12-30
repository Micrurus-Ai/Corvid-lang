# Corvid TypeScript SDK

A Corvid backend describes its public surface as a machine-readable
[Application Contract](../../docs/reference/inventions.md). The TypeScript
SDK turns that contract into a typed browser client with **no hand-written
glue**.

## Two pieces

- **`@corvid-lang/client`** (`client/`) — the generic transport, shipped once
  and reused by every app. It owns the cross-cutting behavior:
  - session-cookie auth (`credentials: "include"`), the
    `/auth/{provider}/login|logout|session` helpers, and the CSRF token
    every state-changing request copies from the `corvid_csrf` cookie,
  - **action** calls (`POST /actions/<name>`), where an action with
    `@approval` resolves to `ApprovalPending` while a reviewer decides,
  - the **route stream** protocol (`chunk`/`completed`/`failed`, plus
    `interrupted` for a lost connection) that `corvid serve` sends for a
    route or an action returning `Stream<T>`,
  - typed errors (`CorvidError`, carrying the status the server answered
    and the parsed error-enum body),
  - cursor **pagination** (`Page<Item>`, `paginate(...)`).
- **Generated `types.ts` + `api.ts`** — produced per app by
  `corvid contract ts-client`. `types.ts` is one `interface` per record
  and a discriminated union per sum/error type (with a `…Meta` map for
  `@status`/`@ui`, kept for a page to read: no server answers with
  `@status` yet, and `corvid check` says so, `W0703`); `api.ts` is a thin, typed `Api` class with one method
  per `action`, delegating to `@corvid-lang/client`. A public agent gets no
  method: a client reaches the backend only through what the source
  declares callable. Nothing cross-cutting is regenerated —
  upgrades to streaming, approvals, grounding, or pagination happen in
  the one shipped package.

## Installing the client

`@corvid-lang/client` is not on npm yet. Build it in a copy of this repository, then install the folder in your project:

```bash
(cd /path/to/Corvid-lang/sdk/typescript/client && npm ci && npm run build)
npm install --install-links /path/to/Corvid-lang/sdk/typescript/client
```

`python scripts/verify_client_package.py --cli target/debug/corvid` packs it as npm would, and installs the packed file into a new project.

`@corvid-lang/react` is installed the same way. It is built with the client beside it, so build the client first:

```bash
(cd /path/to/Corvid-lang/sdk/typescript/react && npm ci && npm run build)
npm install --install-links /path/to/Corvid-lang/sdk/typescript/client /path/to/Corvid-lang/sdk/typescript/react
```

`python scripts/verify_react_package.py --cli target/debug/corvid` checks it, and builds the starter on it.

## Usage

```bash
corvid contract ts-client src/main.cor --out sdk/generated
```

```ts
import { CorvidClient } from "@corvid-lang/client";
import { Api } from "./sdk/generated/api";

const api = new Api(new CorvidClient({ baseUrl: "https://api.example.com" }));

const moved = await api.move_card({ card: 3, to: { variant: "Done" }, position: 0 }); // an action
for await (const event of api.watch_board(7)) {        // an action returning Stream<T>
  if (event.kind === "chunk") render(event.value);
}
api.loginWith_google();                                // auth helper

// A route that returns Stream<Result<Delta, FeedError>>, called by its
// method and path as declared; arguments are typed path values in order.
for await (const event of api.route("GET /boards/{board}/feed", 7)) {
  if (event.kind === "chunk") "ok" in event.value ? render(event.value.ok) : warn(event.value.err);
  if (event.kind === "failed") showError(event.error.detail);  // safe to show
  if (event.kind === "interrupted") offerRetry();               // connection lost
}
await api.route("GET /boards/{board}/feed", 7).result();       // null when it completes
```

A typed `Err` item is a value inside `chunk`, handled in the same loop as
`Ok`. `failed` is a server failure, and its `detail` is a fixed sentence
that never holds a URL or path from the server's error. `interrupted`
means the connection dropped before `completed` or `failed`.

## Calling HTTP routes

Use the method and path from the Corvid declaration. Pass path values in order,
then the query record if declared, then the body if declared.

```ts
const page = await api.route("GET /boards/{board}/entries", 8, { label: "release" });
const note = await api.route("POST /echo", { text: "Ready" });
const html = await api.route("POST /form", { text: "Ready" });
const receipt = await api.route("POST /files", fileInput.files![0]);
```

JSON and cursor pages return their declared public shape. HTML returns a string.
Direct uploads take a browser File. The generated call checks the declared MIME and size limits before sending. A local refusal throws CorvidError with status zero. A raw Bytes request takes a Blob or ArrayBuffer.
An approval-capable ordinary route can return an ApprovalPending decision. HTTP
errors throw CorvidError. The server enforces session, CSRF and upload policy.
Verified webhook routes are callable by their provider and have no generated method.

## React hooks (optional)

`@corvid-lang/react` (`react/`) layers idiomatic hooks over the same client
and the generated `Api`. The hooks are generic — the generated method
signatures specialize them at the call site:

```tsx
import { useCorvidAgent, useCorvidRouteStream, useCorvidPaginated } from "@corvid-lang/react";
import { Api } from "./sdk/generated/api";

const api = new Api(client);

const classify = useCorvidAgent((q: string) => api.classify(q)); // classify.data: Answer | null
const chat = useCorvidRouteStream((m: string) => api.chat(m));        // chat.chunks: string[]
const feed = useCorvidPaginated((c) => api.browse(c ?? ""));     // feed.items: Item[]
```

- `useCorvidAgent` / `useCorvidStream` — invoke an agent, tracking
  `data`/`error`/`loading`, or consume a streaming agent's typed event
  log with accumulated `chunks` and a terminal `result`.
- `useCorvidApprovals` — surface `approval_required` events from a
  stream and resolve them (`approve`/`deny`) through the client.
- `useCorvidPaginated` — cursor pagination with `items`, `loadMore`,
  and `hasMore`.

### React route streams

Pass a generated route or streaming action to `useCorvidRouteStream`. Open it
from an event handler. Mounting or rendering the component sends no request.

```tsx
function BoardFeed({ board }: { board: number }) {
  const feed = useCorvidRouteStream((id: number) => api.route("GET /boards/{board}/feed", id));
  return <>
    <button onClick={() => void feed.start(board)}>Read updates</button>
    {feed.status === "streaming" && <button onClick={feed.cancel}>Stop reading</button>}
    {feed.retry && <button onClick={feed.retry}>Restart feed</button>}
    <output>{feed.status}</output>
    <ul>{feed.chunks.map((item, i) => <li key={i}>{JSON.stringify(item)}</li>)}</ul>
  </>;
}
```

A `chunk` keeps its generated item type, including an application's `Err` value.
The hook retains received chunks on completion, failure, cancellation and interruption.
A server `failed` event exposes its public `error` and `detail`; a rejected HTTP
request exposes a `CorvidError`. An interrupted feed offers `retry()`, which
starts a fresh request and clears the partial list. For streaming actions, check
whether the original action took effect before offering a repeat submission.
Cancelling stops the client's read. A server action may already have run.
A replacement call and unmount both release the active request.

### Prototype components (optional)

`@corvid-lang/react` also ships headless-ish scaffolding components for
standing up an admin panel or demo fast — **not** polished product UI.
They accept `className` for restyling and specialize with the generated
types:

```tsx
import { CorvidAgentForm, CorvidSignIn, CorvidStream } from "@corvid-lang/react";

<CorvidSignIn client={client} providers={["google", "github"]} />
<CorvidAgentForm
  fields={[{ name: "question" }]}
  call={(v) => api.classify(v.question)}
  renderResult={(a) => <p>{a.text}</p>}   // a: Answer, inferred
/>
```

`CorvidAgentForm`, `CorvidStream`, `CorvidApprovalQueue`,
`CorvidGroundedAnswer`, `CorvidReviewQueue`, `CorvidSignIn`. For real
product UI, use the hooks directly.
