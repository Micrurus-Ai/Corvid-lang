import assert from "node:assert/strict";
import { test } from "node:test";
import { CorvidClient, CorvidError, fillPath } from "../target/index.js";
import { LiveConnection } from "../browser/live-connection.js";

// Drive the browser-facing WebSocket boundary without running an endpoint.
function setup(t) {
  const sockets = [];
  class Socket {
    static OPEN = 1;
    sent = [];
    constructor(url, protocol) {
      assert.equal(url.href, "wss://example.test/.well-known/corvid/live");
      assert.deepEqual(protocol, ["corvid.live.v2", "corvid.live.v1"]);
      sockets.push(this);
    }
    open() { this.readyState = 1; this.onopen(); }
    send(text) { this.sent.push(JSON.parse(text)); }
    deliver(id, data) { this.onmessage({ data: JSON.stringify({ id, ...data }) }); }
    close(code) { this.readyState = 3; this.onclose({ code }); }
  }
  const previous = globalThis.WebSocket;
  globalThis.WebSocket = Socket;
  t.after(() => { globalThis.WebSocket = previous; });
  const client = new CorvidClient({ baseUrl: "https://example.test" });
  function subscribe(path) {
    const updates = [], errors = [];
    const stop = client.subscribe(path, ["board", "card"], {
      rows: rows => updates.push(rows),
      error: error => errors.push(error),
    });
    t.after(stop);
    return { stop, updates, errors };
  }
  return { sockets, subscribe };
}

const card = (board, card, title, revision = "9007199254740992") =>
  ({ row: { board, card, title }, revision });

test("reconnect reconciles by composite key and exact revision, then accepts ordered changes", t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { sockets, subscribe } = setup(t);
  const { updates } = subscribe("/cards");
  const socket = sockets[0];
  socket.open();
  const [{ id }] = socket.sent;
  const a = card("a", 1, "keep");
  const b = card("b", 1, "edit");
  const c = card("c", 1, "remove");
  socket.deliver(id, { type: "snapshot", rows: [a, b, c] });
  socket.close(1006);
  t.mock.timers.runAll();
  const next = sockets[1];
  next.open();
  assert.deepEqual(next.sent, [{ type: "subscribe", id, path: "/cards" }]);
  socket.deliver(id, { type: "snapshot", rows: [] });
  const edited = card("b", 1, "missed edit", "9007199254740993");
  next.deliver(id, { type: "snapshot", rows: [edited, a] });
  assert.deepEqual(updates[1], [edited.row, a.row]);
  assert.equal(updates[0][0], updates[1][1]);
  assert.notEqual(updates[0][1], updates[1][0]);
  next.deliver(id, { type: "change", kind: "added", index: 1, ...c });
  next.deliver(id, { type: "change", kind: "updated", index: 2, ...card("b", 1, "later", "9007199254740994") });
  next.deliver(id, { type: "change", kind: "removed", ...c });
  assert.deepEqual(updates.at(-1).map(row => row.title), ["keep", "later"]);
  assert.equal(updates[0][0], updates.at(-1)[0]);
});

// A form's own check counts a line end as the sender will: it asks
// `takesActions`, which must say what `callIfOpen` is about to do.
test("a connection takes actions exactly when it would send one", async t => {
  const { sockets } = setup(t);
  const connection = new LiveConnection("https://example.test");
  const answers = () => {
    const takes = connection.takesActions();
    const call = connection.callIfOpen("order", { form: "" });
    call?.catch(() => {});
    assert.equal(takes, call !== undefined);
    return takes;
  };
  assert.equal(answers(), false, "before it is opened");
  t.after(connection.subscribe("/cards", ["card"], { rows() {}, error() {} }));
  const [socket] = sockets;
  assert.equal(answers(), false, "while it connects");
  socket.protocol = "corvid.live.v1";
  socket.open();
  assert.equal(answers(), false, "with a server that takes no action over it");
  socket.protocol = "corvid.live.v2";
  assert.equal(answers(), true, "open");
  socket.close(1006);
  assert.equal(answers(), false, "closed");
});

test("forbidden retires one id and unsubscribe releases the last subscriber once", t => {
  const { sockets, subscribe } = setup(t);
  const first = subscribe("/cards");
  const socket = sockets[0];
  socket.open();
  const second = subscribe("/other/cards");
  assert.equal(sockets.length, 1);
  const [a, b] = socket.sent.map(frame => frame.id);
  assert.notEqual(a, b);
  socket.deliver(a, { type: "error", code: "forbidden" });
  assert.ok(first.errors[0] instanceof CorvidError);
  assert.equal(first.errors[0].status, 403);
  socket.deliver(a, { type: "snapshot", rows: [] });
  assert.deepEqual(first.updates, []);
  socket.deliver(b, { type: "snapshot", rows: [] });
  assert.deepEqual(second.updates, [[]]);
  first.stop();
  second.stop();
  second.stop();
  assert.deepEqual(socket.sent.slice(2), [{ type: "unsubscribe", id: b }]);
  assert.equal(socket.readyState, 3);
});

test("invalid replacement snapshot never publishes partial or collapsed rows", async t => {
  const { sockets, subscribe } = setup(t);
  const sub = subscribe("/cards");
  const socket = sockets[0];
  socket.open();
  const [{ id }] = socket.sent;
  const a = card("board", 1, "first");
  socket.deliver(id, { type: "snapshot", rows: [a] });
  socket.deliver(id, { type: "snapshot", rows: [a, a] });
  await Promise.resolve();
  assert.deepEqual(sub.updates, [[a.row]]);
  assert.match(sub.errors[0].message, /duplicate/i);
});

test("session invalidation ends every subscription without retrying", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { sockets, subscribe } = setup(t);
  const a = subscribe("/cards"), b = subscribe("/other/cards");
  sockets[0].open();
  sockets[0].close(1008);
  await Promise.resolve();
  for (const sub of [a, b]) assert.equal(sub.errors[0].body.code, "invalid_session");
  t.mock.timers.runAll();
  assert.equal(sockets.length, 1);
});

test("unmount while disconnected cancels resubscription", t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { sockets, subscribe } = setup(t);
  const sub = subscribe("/cards");
  sockets[0].open();
  sockets[0].close(1006);
  sub.stop();
  t.mock.timers.runAll();
  assert.equal(sockets.length, 1);
});

test("the page shares a socket and keeps other owners active after one unmounts", t => {
  const { sockets, subscribe } = setup(t);
  const page = {};
  const previousWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
  const previousLocation = Object.getOwnPropertyDescriptor(globalThis, "location");
  Object.defineProperty(globalThis, "window", { configurable: true, value: page });
  Object.defineProperty(globalThis, "location", { configurable: true, value: new URL("https://example.test") });
  t.after(() => {
    if (previousWindow) Object.defineProperty(globalThis, "window", previousWindow);
    else delete globalThis.window;
    if (previousLocation) Object.defineProperty(globalThis, "location", previousLocation);
    else delete globalThis.location;
  });
  const first = subscribe("/cards");
  const client = new CorvidClient({baseUrl: location.origin});
  const release = client.subscribe("/other", ["id"], { rows() {}, error(e) { throw e; } });
  t.after(release);
  assert.equal(sockets.length, 1);
  sockets[0].open();
  assert.equal(sockets[0].sent.length, 2);
  first.stop();
  assert.equal(sockets[0].readyState, 1);
  release();
  assert.equal(sockets[0].readyState, 3);
});

test("typed route arguments fill complete segments and retain literal values", () => {
  assert.equal(fillPath("/boards/{board}/{name}", {board: 7, name: "{board}/a b"}),
    "/boards/7/%7Bboard%7D%2Fa%20b");
  assert.equal(fillPath("/board-{board}", {board: 7}), "/board-7");
  assert.throws(() => fillPath("/{board}", {board: 2 ** 53}), /inexact/i);
  assert.throws(() => fillPath("/{board}", {}), /missing/i);
  for (const name of [".", "..", ""]) {
    assert.throws(() => fillPath("/boards/{name}/edit", {name}), /path/i);
  }
  assert.throws(() => fillPath("/boards/.{name}/edit", {name: "."}), /change the route/);
  assert.equal(fillPath("/boards/{name}", {name: "a.b"}), "/boards/a.b");
});

test("cleanup suppresses a queued terminal error for the released owner", async t => {
  const { sockets, subscribe } = setup(t);
  const removed = subscribe("/removed");
  const retained = subscribe("/retained");
  sockets[0].open();
  sockets[0].close(1008);
  removed.stop();
  await Promise.resolve();
  assert.deepEqual(removed.errors, []);
  assert.equal(retained.errors[0].body.code, "invalid_session");
});
