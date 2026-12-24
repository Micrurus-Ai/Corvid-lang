import assert from "node:assert/strict";
import test from "node:test";
import { createElement, StrictMode } from "react";
import { act, create } from "react-test-renderer";
import { CorvidClient } from "@corvid-lang/client";
import { useCorvidRouteStream, type RouteStreamHandle } from "../src/useCorvidRouteStream.js";

type Item = { tag: "ok"; ok: string } | { tag: "err"; err: string };

async function mount() {
  const requests: { path: string; init: RequestInit; body: ReadableStreamDefaultController<Uint8Array> }[] = [];
  const client = new CorvidClient({ baseUrl: "https://example.invalid", fetch: async (path, init) => {
    const body = new ReadableStream<Uint8Array>({ start(controller) {
      requests.push({ path: String(path), init: init!, body: controller });
      init?.signal?.addEventListener("abort", () => controller.error(init.signal?.reason), { once: true });
    } });
    return new Response(body, { headers: { "content-type": "text/event-stream" } });
  } });
  let handle!: RouteStreamHandle<[string], Item>;
  function Chat() {
    handle = useCorvidRouteStream((phrase: string) => client.actionStream<Item>("answer", { phrase }));
    return null;
  }
  let component!: ReturnType<typeof create>;
  await act(() => { component = create(createElement(StrictMode, {}, createElement(Chat))); });
  const frame = (index: number, kind: string, data: unknown) =>
    requests[index].body.enqueue(new TextEncoder().encode(`event: ${kind}\ndata: ${JSON.stringify(data)}\n\n`));
  return { get state() { return handle; }, requests, frame, component };
}

test("an interrupted action keeps its chunks and retries only on explicit request", async () => {
  const app = await mount();
  assert.equal(app.requests.length, 0);
  await act(() => { void app.state.start("hello"); });
  await act(() => {
    app.frame(0, "chunk", { tag: "err", err: "try another provider" });
    app.requests[0].body.close();
  });
  assert.equal(app.state.status, "interrupted");
  assert.deepEqual(app.state.chunks, [{ tag: "err", err: "try another provider" }]);
  assert.equal(app.state.error, null);
  const retry = app.state.retry!;
  await act(() => { void retry(); void retry(); });
  assert.equal(app.requests.length, 2);
  assert.equal(app.requests[1].init.method, "POST");
  assert.equal(app.requests[1].init.body, app.requests[0].init.body);
  assert.deepEqual(app.state.chunks, []);
  await act(() => { app.frame(1, "chunk", { tag: "ok", ok: "answer" }); app.frame(1, "completed", null); });
  assert.equal(app.state.status, "completed");
  assert.deepEqual(app.state.chunks, [{ tag: "ok", ok: "answer" }]);
  assert.equal(app.state.retry, null);
  await act(() => app.component.unmount());
});

test("cancel, replace and unmount abort the actual fetch and ignore old events", async () => {
  const app = await mount();
  await act(() => { void app.state.start("first"); });
  await act(() => { app.frame(0, "chunk", { tag: "ok", ok: "partial" }); });
  await act(() => app.state.cancel());
  assert.ok(app.requests[0].init.signal?.aborted);
  assert.equal(app.state.status, "cancelled");
  assert.equal(app.state.chunks.length, 1);
  assert.equal(app.state.retry, null);
  await act(() => { void app.state.start("second"); void app.state.start("third"); });
  assert.ok(app.requests[1].init.signal?.aborted);
  assert.equal(app.state.status, "streaming");
  assert.deepEqual(app.state.chunks, []);
  await act(() => {
    app.frame(2, "chunk", { tag: "ok", ok: "partial again" });
    app.frame(2, "failed", { error: "budget_exceeded", detail: "Budget reached." });
  });
  assert.equal(app.state.status, "failed");
  assert.deepEqual(app.state.error, { error: "budget_exceeded", detail: "Budget reached." });
  assert.equal(app.state.chunks.length, 1);
  await act(() => { void app.state.start("last"); });
  await act(() => app.component.unmount());
  assert.ok(app.requests[3].init.signal?.aborted);
  assert.equal(app.requests.length, 4);
});
test("a generated route read closes the HTTP response on unmount while waiting for data", { timeout: 10000 }, async () => {
  const { createServer } = await import("node:http");
  const { once } = await import("node:events");
  let received!: () => void;
  let disconnected!: () => void;
  const started = new Promise<void>(resolve => { received = resolve; });
  const closed = new Promise<void>(resolve => { disconnected = resolve; });
  const server = createServer((req, res) => {
    assert.equal(req.method, "GET");
    assert.equal(req.url, "/boards/7/feed");
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.flushHeaders();
    res.on("close", disconnected);
    received();
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  try {
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const client = new CorvidClient({ baseUrl: `http://127.0.0.1:${address.port}` });
    let handle!: RouteStreamHandle<[number], string>;
    function Board() {
      handle = useCorvidRouteStream((board: number) => client.routeStream<string>(
        "GET /boards/{board}/feed", { params: ["board"], query: false, body: null }, [board]));
      return null;
    }
    let component!: ReturnType<typeof create>;
    await act(() => { component = create(createElement(Board)); });
    await act(async () => { void handle.start(7); await started; });
    await act(() => component.unmount());
    await closed;
  } finally {
    server.closeAllConnections();
    server.close();
  }
});
test("an HTTP rejection keeps its status and offers no retry", async () => {
  const client = new CorvidClient({ baseUrl: "https://example.invalid", fetch: async () =>
    Response.json({ error: "forbidden", detail: "Board access denied." }, { status: 403 }) });
  let state!: RouteStreamHandle<[], number>;
  function Board() {
    state = useCorvidRouteStream(() => client.actionStream<number>("read_board", {}));
    return null;
  }
  let component!: ReturnType<typeof create>;
  await act(() => { component = create(createElement(Board)); });
  await act(() => state.start());
  assert.equal(state.status, "failed");
  assert.ok(state.error && "status" in state.error);
  assert.equal(state.error.status, 403);
  assert.deepEqual(state.error.body, { error: "forbidden", detail: "Board access denied." });
  assert.equal(state.retry, null);
  await act(() => component.unmount());
});
test("the scaffold form submits its fields and renders the returned items", async () => {
  const { CorvidRouteStreamForm } = await import("../src/components/CorvidRouteStreamForm.js");
  const inputs: unknown[] = [];
  const client = new CorvidClient({ baseUrl: "https://example.invalid", fetch: async (_, init) => {
    inputs.push(JSON.parse(String(init?.body)));
    return new Response('event: chunk\ndata: "hello"\n\nevent: completed\ndata: null\n\n');
  } });
  let component!: ReturnType<typeof create>;
  await act(() => { component = create(createElement(CorvidRouteStreamForm<string>, {
    fields: [{ name: "topic" }],
    call: (values: Record<string, string>) => client.actionStream<string>("watch", values),
  })); });
  assert.deepEqual(inputs, []);
  await act(() => component.root.findByType("input").props.onChange({ target: { value: "boards" } }));
  await act(() => component.root.findByType("form").props.onSubmit({ preventDefault() {} }));
  assert.deepEqual(inputs, [{ topic: "boards" }]);
  assert.equal(component.root.findByType("li").children.join(""), "hello");
  await act(() => component.unmount());
});
