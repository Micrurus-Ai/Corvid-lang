// One route per action: who may call it, the check on what arrived, the work.
import express, { type NextFunction, type Request, type Response } from "express";
import type { ZodType } from "zod";
import type { BoardScreen, Card, Column, Step } from "../shared/types";
import type { Board } from "./db";
import type { Model } from "./model";
import { ask, goal, moveCard, newCard, selectCard } from "./schemas";

export interface Caller {
  id: string;
  permissions: string[];
}

// Sign-in is assumed to exist and to put the caller on the request.
type Signed = Request & { caller?: Caller };

const requires = (permission: string) => (request: Signed, response: Response, next: NextFunction) => {
  if (!request.caller) return response.status(401).json({ error: "authentication required" });
  if (!request.caller.permissions.includes(permission)) return response.status(403).json({ error: "insufficient authority" });
  next();
};

function input<T>(schema: ZodType<T>, request: Request, response: Response): T | undefined {
  const parsed = schema.safeParse(request.body);
  if (parsed.success) return parsed.data;
  const first = parsed.error.issues[0];
  response.status(400).json({ error: "invalid_input", field: first?.path.join("."), detail: first?.message });
  return undefined;
}

const label: Record<Column, string> = { Planned: "Planned", InProgress: "In progress", Done: "Done" };
const noAnswer = "The assistant could not answer that. Set a provider key to ask anything.";

export function boardRoutes(board: Board, model: Model) {
  const routes = express.Router();
  routes.use(express.json());

  async function planGoal(text: string): Promise<{ ok: true; cards: Card[] } | { ok: false; error: string }> {
    try {
      const tasks = await model.plan(text);
      return { ok: true, cards: board.addAll(tasks.map((task) => task.title)) };
    } catch {
      return { ok: false, error: "The model could not plan that goal. Set a provider key to plan any goal." };
    }
  }

  async function carryOut(selected: Card | null, step: Step | null): Promise<string> {
    if (!step) return noAnswer;
    switch (step.step) {
      case "Plan": {
        const planned = await planGoal(step.goal);
        return planned.ok ? `Planned "${step.goal}" into ${planned.cards.length} cards.` : planned.error;
      }
      case "Add":
        return `Added "${board.add(step.title, "Planned", 0).title}".`;
      case "Move": {
        if (!selected) return "Select a card first, then ask to move it.";
        const moved = board.move({ card: selected.id, to: step.to, position: selected.position, revision: selected.revision });
        return moved?.ok ? `Moved "${moved.card.title}" to ${label[moved.card.column]}.` : "That card changed before it could be moved. Ask again.";
      }
      case "Say":
        return step.text;
    }
  }

  routes.get("/board", requires("board.view"), (request: Signed, response) => {
    const owner = request.caller!.id;
    const screen: BoardScreen = { cards: board.cards(), selected: board.selected(owner), reply: board.reply(owner) };
    response.json(screen);
  });

  routes.post("/actions/add_card", requires("board.edit"), (request, response) => {
    const sent = input(newCard, request, response);
    if (sent) response.json(board.add(sent.title, "Planned", 0));
  });

  routes.post("/actions/plan_goal", requires("board.edit"), async (request, response) => {
    const sent = input(goal, request, response);
    if (sent) response.json(await planGoal(sent.goal));
  });

  routes.post("/actions/move_card", requires("board.edit"), (request, response) => {
    const sent = input(moveCard, request, response);
    if (!sent) return;
    const moved = board.move(sent);
    if (!moved) return response.status(404).json({ error: "no such card" });
    response.json(moved);
  });

  routes.post("/actions/select_card", requires("board.view"), (request: Signed, response) => {
    const sent = input(selectCard, request, response);
    if (sent) response.json(board.select(request.caller!.id, sent.card));
  });

  routes.post("/actions/ask", requires("board.edit"), async (request: Signed, response) => {
    const sent = input(ask, request, response);
    if (!sent) return;
    const owner = request.caller!.id;
    const selected = board.selected(owner);
    const step = await model.nextStep(sent.message, selected).catch(() => null);
    response.json(board.keepReply(owner, await carryOut(selected, step)));
  });

  return routes;
}
