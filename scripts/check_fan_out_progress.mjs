// Protocol fixtures for the form handler. Live admission is checked separately.
import assert from "node:assert/strict";
import { resumeRun, showRunProgress } from "../crates/corvid-runtime/src/page_scripts/action-progress.js";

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
let reply;
globalThis.fetch = async (url, options) => {
    assert.equal(url.pathname, "/runs/r1");
    assert.equal(options.method ?? "GET", "GET");
    reads++;
    return reply;
};
const group = {id: "g1", label: "parallel for doc", parent: null, total: 40,
    completed: 9, running: 6, errored: 1, cancelled: 2, closed: false};
const empty = {...group, id: "g2", parent: {group: "g1", index: 3}, total: 0,
    completed: 0, running: 0, errored: 0, cancelled: 0, closed: true};

function snapshot(id, state, groups) {
    source.dispatchEvent(new MessageEvent("progress", {origin: location.origin, lastEventId: id,
        data: JSON.stringify({run: "r1", groups, state})}));
}
for (const [state, code, body, line] of [
    ["failed", 500, {detail: "Model unavailable"}, "Action failed (HTTP 500)."],
    // A declared error case says "Not done", as the activity panel does,
    // naming a choice's variant, else the status.
    ["returned", 422, {tag: "err", err: {tag: "variant", type: "Lookup", variant: "NotFound", fields: [7]}}, "Not done: Not found."],
    ["returned", 422, {tag: "err", err: {card: 0}}, "Not done (HTTP 422)."],
    ["succeeded", 200, [1, 2], "Action succeeded (HTTP 200)."],
    ["cancelled", 499, {error: "cancelled"}, "Action cancelled (HTTP 499)."],
]) {
    reply = Response.json({run: "r1", state, groups: [], result: {status: code, body}});
    const done = showRunProgress(response, receipt, status, output);
    snapshot("0", "queued", []);
    assert.equal(status.textContent, "Action queued.");
    snapshot("1", "waiting", []);
    assert.equal(status.textContent, "Action waiting.");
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
    assert.equal(await done, line);
    assert.equal(output.text, JSON.stringify(body));
    assert.equal(source.readyState, EventSource.CLOSED);
}
const invalid = showRunProgress(response, receipt, status, output);
snapshot("1", "running", [{...group, total: 1}]);
assert.equal(await invalid, "Invalid action progress.");
for (const [code, message] of [[401, "Sign in to read this run."], [403, "Permission denied. Check your access."],
    [404, "Run unavailable or expired."]]) {
    reply = new Response(null, {status: code});
    const ended = showRunProgress(response, receipt, status, output);
    source.close();
    source.onerror();
    assert.equal(await ended, message);
    assert.equal(output.text, "");
}
await assert.rejects(showRunProgress(response, {...receipt, progress: "//elsewhere.example/"}, status, output));
assert.equal(reads, 8);
const capability = {status: "/runs/{run}", stream: "/runs/{run}/progress"};
const previousSource = source;
reply = Response.json({run: "r1", action: "other"});
await assert.rejects(resumeRun("r1", "summarize", capability, status, output), /Unexpected action run/);
reply = new Response(null, {status: 404});
await resumeRun("r1", "summarize", capability, status, output);
assert.equal(status.textContent, "Run unavailable or expired.");
assert.equal(output.text, "");
assert.equal(source, previousSource);
console.log("Passed snapshot replacement, count, reconnect-state and terminal receipt fixtures.");
