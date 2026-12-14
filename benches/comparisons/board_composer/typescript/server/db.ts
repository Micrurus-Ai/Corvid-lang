// The same shapes a fourth time, as tables, and the queries over them.
import { DatabaseSync } from "node:sqlite";
import type { Card, Column, MoveCard, MoveResult } from "../shared/types";

export function openBoard(path: string) {
  const db = new DatabaseSync(path);
  db.exec(`
    CREATE TABLE IF NOT EXISTS card (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 80),
      "column" TEXT NOT NULL CHECK ("column" IN ('Planned', 'InProgress', 'Done')),
      position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 500),
      revision INTEGER NOT NULL DEFAULT 1
    );
    CREATE TABLE IF NOT EXISTS selection (owner TEXT PRIMARY KEY, card INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS reply (owner TEXT PRIMARY KEY, text TEXT NOT NULL);
  `);

  const read = (id: number) => db.prepare(`SELECT id, title, "column", position, revision FROM card WHERE id = ?`).get(id) as unknown as Card | undefined;

  return {
    cards(): Card[] {
      return db.prepare(`SELECT id, title, "column", position, revision FROM card ORDER BY "column", position, id`).all() as unknown as Card[];
    },
    add(title: string, column: Column, position: number): Card {
      const added = db.prepare(`INSERT INTO card (title, "column", position) VALUES (?, ?, ?)`).run(title, column, position);
      return read(Number(added.lastInsertRowid))!;
    },
    addAll(titles: string[]): Card[] {
      db.exec("BEGIN");
      try {
        const added = titles.map((title) => this.add(title, "Planned", 0));
        db.exec("COMMIT");
        return added;
      } catch (error) {
        db.exec("ROLLBACK");
        throw error;
      }
    },
    move(move: MoveCard): MoveResult | null {
      const changed = db
        .prepare(`UPDATE card SET "column" = ?, position = ?, revision = revision + 1 WHERE id = ? AND revision = ?`)
        .run(move.to, move.position, move.card, move.revision);
      const now = read(move.card);
      if (!now) return null;
      return changed.changes === 1 ? { ok: true, card: now } : { ok: false, conflict: now };
    },
    select(owner: string, card: number): Card | null {
      const found = read(card);
      if (!found) return null;
      db.prepare(`INSERT INTO selection (owner, card) VALUES (?, ?) ON CONFLICT (owner) DO UPDATE SET card = excluded.card`).run(owner, card);
      return found;
    },
    selected(owner: string): Card | null {
      const row = db.prepare(`SELECT card FROM selection WHERE owner = ?`).get(owner) as { card: number } | undefined;
      return row ? read(row.card) ?? null : null;
    },
    keepReply(owner: string, text: string): string {
      db.prepare(`INSERT INTO reply (owner, text) VALUES (?, ?) ON CONFLICT (owner) DO UPDATE SET text = excluded.text`).run(owner, text);
      return text;
    },
    reply(owner: string): string | null {
      const row = db.prepare(`SELECT text FROM reply WHERE owner = ?`).get(owner) as { text: string } | undefined;
      return row?.text ?? null;
    },
  };
}

export type Board = ReturnType<typeof openBoard>;
