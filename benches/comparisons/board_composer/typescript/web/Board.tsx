// The page: the composer, the reply, and the cards in their columns.
import { type FormEvent, useCallback, useEffect, useState } from "react";
import type { BoardScreen, Card, Column } from "../shared/types";
import { api } from "./api";

const columns: { column: Column; label: string }[] = [
  { column: "Planned", label: "Planned" },
  { column: "InProgress", label: "In progress" },
  { column: "Done", label: "Done" },
];

function Composer({ onDone }: { onDone: () => Promise<void> }) {
  const [message, setMessage] = useState("");
  const [sending, setSending] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  async function send(event: FormEvent) {
    event.preventDefault();
    const text = message.trim();
    if (text.length < 1 || text.length > 200) {
      setProblem("Write between 1 and 200 characters.");
      return;
    }
    setSending(true);
    setProblem(null);
    try {
      await api.ask({ message: text });
      setMessage("");
      await onDone();
    } catch (error) {
      setProblem(error instanceof Error ? error.message : "Something went wrong.");
    } finally {
      setSending(false);
    }
  }

  return (
    <form onSubmit={send}>
      <label>
        Message
        <input value={message} onChange={(event) => setMessage(event.target.value)} required minLength={1} maxLength={200} disabled={sending} />
      </label>
      <button type="submit" disabled={sending}>Send</button>
      {problem && <p role="alert">{problem}</p>}
    </form>
  );
}

function CardPanel({ card, selected, onChanged }: { card: Card; selected: boolean; onChanged: () => Promise<void> }) {
  const others = columns.filter((other) => other.column !== card.column);
  return (
    <section aria-label={card.title} data-selected={selected}>
      <h3>{card.title}</h3>
      {selected ? <span>Selected</span> : <button onClick={() => api.selectCard(card.id).then(onChanged)}>Select</button>}
      {others.map((other) => (
        <button
          key={other.column}
          onClick={() => api.moveCard({ card: card.id, to: other.column, position: card.position, revision: card.revision }).then(onChanged)}
        >
          Move to {other.label}
        </button>
      ))}
    </section>
  );
}

export function Board() {
  const [screen, setScreen] = useState<BoardScreen | null>(null);
  const refresh = useCallback(async () => setScreen(await api.board()), []);
  useEffect(() => void refresh(), [refresh]);
  if (!screen) return <p>Loading…</p>;

  return (
    <main>
      <h1>Project board</h1>
      <aside aria-label="Ask the board, and what was done">
        <Composer onDone={refresh} />
        <p>{screen.reply ? `Assistant: ${screen.reply}` : "Write a goal to plan, a card to add, or what to do with the selected card."}</p>
      </aside>
      <div>
        {columns.map(({ column, label }) => (
          <section key={column} aria-label={label}>
            <h2>{label}</h2>
            {screen.cards
              .filter((card) => card.column === column)
              .map((card) => (
                <CardPanel key={card.id} card={card} selected={screen.selected?.id === card.id} onChanged={refresh} />
              ))}
          </section>
        ))}
      </div>
    </main>
  );
}
