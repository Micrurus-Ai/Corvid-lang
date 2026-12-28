// Run by scripts/verify_generated_route_stream.py against `corvid serve`
// on route_stream.cor, after `corvid contract ts-client` generated
// ./api.ts beside the client's sources. It checks the three outcomes a
// frontend must tell apart: a handled application error (an `Err` chunk),
// a server failure (`failed`) and a lost connection (`interrupted`).
//
// Usage: node route-stream.js <server url> <url of a proxy that drops the
// connection after the first event>

import { Api } from "./api.js";
import { CorvidClient, CorvidError, type RouteEvent } from "./index.js";

declare const process: { argv: string[]; env: Record<string, string | undefined>; exitCode?: number };

const [serverUrl, droppingProxyUrl] = process.argv.slice(2);

function check(condition: boolean, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

async function collect<Item>(stream: AsyncIterable<RouteEvent<Item>>): Promise<RouteEvent<Item>[]> {
  const events: RouteEvent<Item>[] = [];
  for await (const event of stream) events.push(event);
  return events;
}

async function rejection(promise: Promise<unknown>): Promise<CorvidError> {
  try {
    await promise;
  } catch (error) {
    check(error instanceof CorvidError, `expected a CorvidError, got ${error} (${error instanceof Error ? error.cause : ""})`);
    return error;
  }
  throw new Error("expected the promise to reject");
}

const api = new Api(new CorvidClient({ baseUrl: serverUrl }));

// Exercise every declared request representation on the real HTTP boundary.
// An inherited content-type must never suppress a browser's multipart boundary.
const routes = new Api(new CorvidClient({ baseUrl: serverUrl, headers: { "Content-Type": "application/json" } }));
const page = await routes.route("GET /boards/{board}/entries", 8, { label: "a + b & c" });
check(page.items[0]?.text === "a + b & c" && page.next_cursor === "8" && page.has_more, "cursor page");
const flags = await routes.route("POST /flags", [[42, true]]);
check(flags[0][0] === 42 && flags[0][1], "non-string map keys round trip as typed pairs");
const nested = await routes.route("POST /nested", { text: "layered" });
check("ok" in nested && "ok" in nested.ok && nested.ok.ok.text === "layered", "nested public result types");
// A returned refusal arrives as a thrown error that lists each refused value.
check((await routes.route("GET /shelves/{name}", "Poetry")).ok === "Poetry", "a value the rule allows");
const refusal = await rejection(routes.route("GET /shelves/{name}", "P"));
check(refusal.status === 400 && refusal.refused.length === 1, `refusal: ${JSON.stringify(refusal.body)}`);
const [entry] = refusal.refused;
check(entry.path === "name" && entry.rule === "len_between(2, 60)" && !entry.missing
  && entry.message === "Write text of 2 to 60 characters.", `refused entry: ${JSON.stringify(entry)}`);
const echo = await routes.route("POST /echo", { text: "json" });
check(echo.text === "json", "JSON record");
const html = await routes.route("POST /form", { text: "x + y" });
check(html.includes("<p>x + y</p>"), "form to HTML");
const bytes = await routes.route("POST /digest", Uint8Array.from([0, 128, 255]).buffer);
check(bytes === "AID_", "raw bytes round trip");
const file = new File(["abc"], "notes.txt", { type: "text/plain" });
const receipt = await routes.route("POST /files", file);
check(receipt.text === "abc", "multipart file");
const fileEvents = await collect(routes.route("POST /files/feed", file));
check(fileEvents[0].kind === "chunk" && "ok" in fileEvents[0].value && fileEvents[0].value.ok.text === "board 3", "multipart stream");
const invalidFiles = new Api(new CorvidClient({ baseUrl: serverUrl, fetch: () => { throw Error("unexpected network call"); } }));
for (const [invalidFile, code] of [
  [new File(["x"], "x.png", { type: "image/png" }), "unsupported_media_type"],
  [new File(["x".repeat(33)], "x.txt", { type: "text/plain" }), "upload_too_large"],
] as const) {
  const error = await rejection(invalidFiles.route("POST /files", invalidFile));
  check(error.status === 0 && (error.body as { error: string }).error === code, "upload policy before dispatch");
}
const input = { text: "review this" };
check((await rejection(routes.route("POST /send", input))).status === 401, "login is required");
const cookie = process.env.CORVID_TEST_COOKIE;
check(cookie !== undefined, "test session was seeded");
const signed = new Api(new CorvidClient({ baseUrl: serverUrl, headers: { cookie } }));
check((await rejection(signed.route("POST /send", input))).status === 403, "a cookie alone cannot authorize a write");
Object.defineProperty(globalThis, "document", { value: { cookie: cookie.split("; ")[1] }, configurable: true });
const decision = await signed.route("POST /send", input);
check("kind" in decision && decision.kind === "approval_pending" && decision.poll.endsWith(decision.approvalId),
  "a signed request with the matching CSRF token queues the declared approval");
Reflect.deleteProperty(globalThis, "document");

// A handled application error is a value in the same loop as Ok, and the
// route still completes, with null.
const feed = await collect(api.route("GET /boards/{board}/feed", 7));
check(feed.map((e) => e.kind).join() === "chunk,chunk,completed", `feed: ${JSON.stringify(feed)}`);
const [first, second, end] = feed;
check(first.kind === "chunk" && "ok" in first.value && first.value.ok.text === "board 7", `Ok chunk: ${JSON.stringify(first)}`);
check(
  second.kind === "chunk" && "err" in second.value && second.value.err.variant === "Paused"
    && second.value.err.fields?.[0] === "rate limited",
  `Err chunk: ${JSON.stringify(second)}`,
);
check(end.kind === "completed" && end.value === null, `completed: ${JSON.stringify(end)}`);
const completed: null = await api.route("GET /boards/{board}/feed", 7).result();
check(completed === null, "result() of a completed route is null");

// A server failure is `failed`, with a public sentence that never holds
// the refused URL or the path in it.
const broken = await collect(api.route("GET /boards/{board}/broken", 7));
check(broken.map((e) => e.kind).join() === "chunk,failed", `broken: ${JSON.stringify(broken)}`);
const failed = broken[1];
check(failed.kind === "failed" && failed.error.error === "handler_failed", `failed: ${JSON.stringify(failed)}`);
for (const leak of ["127.0.0.1", "/Users/ops", "http"]) {
  check(!failed.error.detail.includes(leak), `failed.detail leaked ${leak}: ${failed.error.detail}`);
}
const serverFailure = await rejection(api.route("GET /boards/{board}/broken", 7).result());
check((serverFailure.body as { error?: string }).error === "handler_failed", `result() on failed: ${serverFailure.message}`);

// A connection lost before `completed` or `failed` is `interrupted`.
const dropping = new Api(new CorvidClient({ baseUrl: droppingProxyUrl }));
const lost = await collect(dropping.route("GET /boards/{board}/feed", 7));
check(lost.map((e) => e.kind).join() === "chunk,interrupted", `lost: ${JSON.stringify(lost)}`);
const interrupted = await rejection(dropping.route("GET /boards/{board}/feed", 7).result());
check(interrupted.message.includes("connection was lost"), `result() on interrupted: ${interrupted.message}`);

// A path value the server would read differently is refused before any
// request is sent.
let refused = false;
try {
  api.route("GET /boards/{board}/feed", 2 ** 60);
} catch {
  refused = true;
}
check(refused, "an inexact Int path value must be refused");

// The routes table is checked at compile time; these lines must not
// compile, and tsc fails the run if one does.
async function compileTimeChecks() {
  // @ts-expect-error the upload route requires a File.
  api.route("POST /files", "notes.txt");
  // @ts-expect-error JSON must match the declared Delta type.
  api.route("POST /echo", { text: 3 });
  // @ts-expect-error the query argument is required.
  api.route("GET /boards/{board}/entries", 8);
  // @ts-expect-error board is an Int path parameter.
  api.route("GET /boards/{board}/feed", "7");
  // @ts-expect-error the route needs its path parameter.
  api.route("GET /boards/{board}/feed");
  // @ts-expect-error no such route is declared.
  api.route("GET /boards/{board}/missing", 7);
  // @ts-expect-error a route stream completes with null, not a value.
  const value: string = await api.route("GET /boards/{board}/feed", 7).result();
  return value;
}
void compileTimeChecks;

console.log("Generated client passed JSON, cursor page, HTML, raw bytes, uploads, session, CSRF, approval, refusal and stream checks.");
