// The same shapes a third time, as the JSON Schema the model is held to,
// then the call, then reading the reply back into the checked shape.
import OpenAI from "openai";
import type { Card, PlannedCard, Step } from "../shared/types";
import { plannedCards, step } from "./schemas";

export interface Model {
  plan(goal: string): Promise<PlannedCard[]>;
  nextStep(message: string, selected: Card | null): Promise<Step>;
}

const plannedCardsSchema = {
  type: "object",
  properties: {
    tasks: {
      type: "array",
      items: {
        type: "object",
        properties: { title: { type: "string" } },
        required: ["title"],
        additionalProperties: false,
      },
    },
  },
  required: ["tasks"],
  additionalProperties: false,
} as const;

const variant = (name: string, field: string, type: object) => ({
  type: "object",
  properties: { step: { type: "string", enum: [name] }, [field]: type },
  required: ["step", field],
  additionalProperties: false,
});

const stepSchema = {
  type: "object",
  properties: {
    answer: {
      anyOf: [
        variant("Plan", "goal", { type: "string" }),
        variant("Add", "title", { type: "string" }),
        variant("Move", "to", { type: "string", enum: ["Planned", "InProgress", "Done"] }),
        variant("Say", "text", { type: "string" }),
      ],
    },
  },
  required: ["answer"],
  additionalProperties: false,
} as const;

export function openAiModel(client: OpenAI, name: string): Model {
  async function answer(prompt: string, schemaName: string, schema: object): Promise<unknown> {
    const reply = await client.chat.completions.create({
      model: name,
      messages: [{ role: "user", content: prompt }],
      response_format: { type: "json_schema", json_schema: { name: schemaName, strict: true, schema: schema as Record<string, unknown> } },
    });
    const text = reply.choices[0]?.message.content;
    if (!text) throw new Error("the model gave no answer");
    return JSON.parse(text);
  }

  return {
    async plan(goal) {
      const prompt = `Break this goal into three to five tasks. Give each a short title of a few words: ${JSON.stringify(goal)}`;
      return plannedCards.parse(await answer(prompt, "planned_cards", plannedCardsSchema)).tasks;
    },
    async nextStep(message, selected) {
      const prompt = [
        `A person is using a task board. The card they have selected, if any: ${JSON.stringify(selected)}`,
        `They write: ${JSON.stringify(message)}`,
        "Answer with one step. Plan when they give a goal to break into cards. Add when they name one new card.",
        "Move when the message means the selected card belongs in another column: Planned, InProgress or Done.",
        "Say a short reply only when there is nothing to change on the board.",
      ].join("\n");
      const raw = answerOf(await answer(prompt, "step", stepSchema));
      return step.parse(raw);
    },
  };
}

function answerOf(reply: unknown): unknown {
  if (typeof reply !== "object" || reply === null || !("answer" in reply)) throw new Error("the model's answer has no `answer`");
  return (reply as { answer: unknown }).answer;
}
