// The same actions again, as functions the page can call.
import type { Ask, BoardScreen, Card, MoveCard, MoveResult } from "../shared/types";

async function call<T>(path: string, body?: unknown): Promise<T> {
  const response = await fetch(path, {
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? {} : { "Content-Type": "application/json", "X-CSRF-Token": csrfToken() },
    credentials: "same-origin",
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) {
    const problem = (await response.json().catch(() => ({}))) as { error?: string; detail?: string };
    throw new Error(problem.detail ?? problem.error ?? `the server answered ${response.status}`);
  }
  return (await response.json()) as T;
}

function csrfToken(): string {
  return document.cookie.split("; ").find((pair) => pair.startsWith("csrf="))?.slice(5) ?? "";
}

export const api = {
  board: () => call<BoardScreen>("/board"),
  ask: (sent: Ask) => call<string>("/actions/ask", sent),
  moveCard: (sent: MoveCard) => call<MoveResult>("/actions/move_card", sent),
  selectCard: (card: number) => call<Card | null>("/actions/select_card", { card }),
};
