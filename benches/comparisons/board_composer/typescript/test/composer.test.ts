// The usual-stack version does what the Corvid board's composer does, with a
// stand-in model: a goal becomes cards, a card is added, the selected card is
// moved, and a caller without the permission is refused.
import assert from "node:assert/strict";
import express from "express";
import type { AddressInfo } from "node:net";
import { openBoard } from "../server/db";
import type { Model } from "../server/model";
import { boardRoutes, type Caller } from "../server/routes";

const model: Model = {
  async plan() {
    return [{ title: "Choose a name" }, { title: "Write the first issue" }, { title: "Build the sign-up page" }];
  },
  async nextStep(message, selected) {
    if (message.startsWith("Launch")) return { step: "Plan", goal: message };
    if (message.startsWith("Add")) return { step: "Add", title: "Book the venue" };
    if (message.startsWith("Move") && selected) return { step: "Move", to: "Done" };
    if (message.startsWith("Move")) return { step: "Move", to: "Done" };
    throw new Error("nobody recorded an answer");
  },
};

const board = openBoard(":memory:");
board.add("Plan the release", "Planned", 0);
const seeded = board.add("Review the changes", "InProgress", 1);

const callers: Record<string, Caller> = {
  editor: { id: "ada", permissions: ["board.view", "board.edit"] },
  viewer: { id: "vic", permissions: ["board.view"] },
};
const app = express();
app.use((request, _response, next) => {
  (request as express.Request & { caller?: Caller }).caller = callers[request.header("x-test-caller") ?? ""];
  next();
});
app.use(boardRoutes(board, model));
const server = app.listen(0);
const url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;

async function post(path: string, body: unknown, caller = "editor") {
  const response = await fetch(url + path, { method: "POST", headers: { "Content-Type": "application/json", "x-test-caller": caller }, body: JSON.stringify(body) });
  return { status: response.status, body: await response.json() };
}

try {
  assert.equal((await post("/actions/ask", { message: "Launch the newsletter" })).body, 'Planned "Launch the newsletter" into 3 cards.');
  assert.equal((await post("/actions/ask", { message: "Add a card to book the venue" })).body, 'Added "Book the venue".');
  assert.equal((await post("/actions/ask", { message: "Move this one to Done" })).body, "Select a card first, then ask to move it.");
  assert.equal((await post("/actions/select_card", { card: seeded.id })).status, 200);
  assert.equal((await post("/actions/ask", { message: "Move this one to Done" })).body, 'Moved "Review the changes" to Done.');
  assert.match((await post("/actions/ask", { message: "What is the weather" })).body, /could not answer/);
  assert.equal(board.cards().length, 6);
  assert.equal(board.cards().find((card) => card.id === seeded.id)?.column, "Done");
  assert.equal((await post("/actions/ask", { message: "" })).status, 400);
  assert.equal((await post("/actions/ask", { message: "Add one" }, "viewer")).status, 403);
  assert.equal((await post("/actions/ask", { message: "Add one" }, "nobody")).status, 401);
  console.log("the usual-stack composer does what the Corvid one does: 11 checks held");
} finally {
  server.close();
}
