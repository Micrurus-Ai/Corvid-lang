// The shapes the page, the server and the model all have to agree on.
export type Column = "Planned" | "InProgress" | "Done";

export interface Card {
  id: number;
  title: string;
  column: Column;
  position: number;
  revision: number;
}

export interface MoveCard {
  card: number;
  to: Column;
  position: number;
  revision: number;
}

export interface NewCard {
  title: string;
}

export interface Goal {
  goal: string;
}

export interface Ask {
  message: string;
}

export interface PlannedCard {
  title: string;
}

// One step the model may answer with.
export type Step =
  | { step: "Plan"; goal: string }
  | { step: "Add"; title: string }
  | { step: "Move"; to: Column }
  | { step: "Say"; text: string };

export type MoveResult = { ok: true; card: Card } | { ok: false; conflict: Card };

export interface BoardScreen {
  cards: Card[];
  selected: Card | null;
  reply: string | null;
}
