// Protocol fixtures for the form handler. Live admission is checked separately.
import assert from "node:assert/strict";
import { showRunProgress } from "../crates/corvid-cli/src/serve_cmd/action-progress.js";

globalThis.location = new URL("https://app.example/");
globalThis.window = new EventTarget();
globalThis.document = {createTextNode: text => text};
let source;
globalThis.EventSource = class extends EventTarget {
    static CLOSED = 2;
    constructor(url) {
        super();
        assert.equal(url.href, "https://app.example/runs/r1/progress");
        source = this;
    }
    close() { this.readyState = EventSource.CLOSED; }
};
const receipt = {run: "r1", progress: "/runs/r1/progress"};
const response = {url: location.href, headers: new Headers({Location: "/runs/r1"})};
const status = {};
const output = {replaceChildren() { this.text = ""; }, append(text) { this.text += text; }};
let reads = 0;
globalThis.fetch = async (url, options) => {
    assert.equal(url.pathname, "/runs/r1");
    assert.equal(options.method ?? "GET", "GET");
    reads++;
    return Response.json({result: [1, 2]});
};
const group = {id: "g1", label: "parallel for doc", parent: null, total: 40,
    completed: 9, running: 6, errored: 1, cancelled: 2, closed: false};
const empty = {...group, id: "g2", parent: {group: "g1", index: 3}, total: 0,
    completed: 0, running: 0, errored: 0, cancelled: 0, closed: true};

function snapshot(id, state, groups) {
    source.dispatchEvent(new MessageEvent("progress", {origin: location.origin, lastEventId: id,
        data: JSON.stringify({run: "r1", groups, state})}));
}
for (const state of ["failed", "cancelled", "succeeded"]) {
    const done = showRunProgress(response, receipt, status, output);
    snapshot("9007199254740992", "running", [group, empty]);
    assert.match(status.textContent, /12 of 40 finished.*22 pending/);
    assert.match(status.textContent, /Item 4 of g1.*0 of 0 finished/);
    const initial = status.textContent;
    snapshot("9007199254740992", "running", []);
    snapshot("1", "running", []);
    assert.equal(status.textContent, initial);
    source.onerror();
    assert.match(status.textContent, /Reconnecting/);
    snapshot("9007199254740993", state, []);
    assert.equal(await done, "Action " + state + ".");
    assert.equal(output.text, '{"result":[1,2]}');
    assert.equal(source.readyState, EventSource.CLOSED);
}
const invalid = showRunProgress(response, receipt, status, output);
snapshot("1", "running", [{...group, total: 1}]);
assert.equal(await invalid, "Invalid action progress.");
const revoked = showRunProgress(response, receipt, status, output);
source.close();
source.onerror();
assert.equal(await revoked, "Progress is unavailable.");
await assert.rejects(showRunProgress(response, {...receipt, progress: "//elsewhere.example/"}, status, output));
assert.equal(reads, 3);
console.log("Passed snapshot replacement, count, reconnect-state and terminal receipt fixtures.");
