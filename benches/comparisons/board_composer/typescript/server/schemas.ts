// The same shapes again, as checks on what arrives over HTTP and from the model.
import { z } from "zod";

export const column = z.enum(["Planned", "InProgress", "Done"]);

export const moveCard = z.object({
  card: z.number().int(),
  to: column,
  position: z.number().int().min(0).max(500),
  revision: z.number().int(),
});

export const newCard = z.object({ title: z.string().min(1).max(80) });

export const goal = z.object({ goal: z.string().min(1).max(200) });

export const ask = z.object({ message: z.string().min(1).max(200) });

export const selectCard = z.object({ card: z.number().int() });

export const plannedCards = z.object({
  tasks: z.array(z.object({ title: z.string().min(1).max(80) })).min(1),
});

export const step = z.discriminatedUnion("step", [
  z.object({ step: z.literal("Plan"), goal: z.string().min(1).max(200) }),
  z.object({ step: z.literal("Add"), title: z.string().min(1).max(80) }),
  z.object({ step: z.literal("Move"), to: column }),
  z.object({ step: z.literal("Say"), text: z.string() }),
]);
