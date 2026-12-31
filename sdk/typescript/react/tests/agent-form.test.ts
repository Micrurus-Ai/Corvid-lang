import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { act, create, type ReactTestInstance } from "react-test-renderer";
import { CorvidAgentForm, type FieldSpec } from "../src/components/CorvidAgentForm.js";

async function mount(fields: FieldSpec[]) {
  const sent: Record<string, string>[] = [];
  let view!: ReturnType<typeof create>;
  await act(() => {
    view = create(createElement(CorvidAgentForm<number>, { fields, call: async (values) => sent.push(values) }));
  });
  const control = (name: string): ReactTestInstance => view.root.find((node) => typeof node.type === "string" && node.props.name === name);
  return {
    sent,
    control,
    alerts: () => view.root.findAll((node) => node.props.role === "alert").length,
    fill: (name: string, target: { value?: string; checked?: boolean }) => act(() => control(name).props.onChange({ target })),
    submit: () => act(async () => view.root.findByType("form").props.onSubmit({ preventDefault() {} })),
  };
}

test("every field gives its text, touched or not", async () => {
  const form = await mount([{ name: "note" }, { name: "wanted", type: "checkbox" }, { name: "size", options: ["Small", "Large"] }]);
  await form.submit();
  await form.fill("wanted", { checked: true });
  await form.fill("size", { value: "Large" });
  await form.submit();
  assert.deepEqual(form.sent, [{ note: "", wanted: "false", size: "" }, { note: "", wanted: "true", size: "Large" }]);
});

test("text that is not JSON is said beside its box and never sent", async () => {
  const form = await mount([{ name: "tags", type: "json" }]);
  await form.fill("tags", { value: "red, green" });
  await form.submit();
  assert.deepEqual([form.sent.length, form.alerts(), form.control("tags").props["aria-invalid"]], [0, 1, true]);
  await form.fill("tags", { value: '["red"]' });
  await form.submit();
  assert.deepEqual([form.sent, form.alerts()], [[{ tags: '["red"]' }], 0]);
});

test("a refused box says its field's sentence, until it is edited", async () => {
  const form = await mount([{ name: "seats", type: "number", min: 1, max: 9, refused: "Write a number between 1 and 9.", unreadable: "Write a whole number." }]);
  const { min, max, onInvalid, onInput } = form.control("seats").props;
  assert.deepEqual({ min, max }, { min: 1, max: 9 });
  const said: string[] = [];
  const box = (validity: object) => ({ currentTarget: { validity, setCustomValidity: (words: string) => said.push(words) } });
  onInvalid(box({ rangeOverflow: true }));
  onInvalid(box({ badInput: true }));
  // An empty box is told what the browser says for one.
  onInvalid(box({ valueMissing: true }));
  onInput(box({}));
  assert.deepEqual(said, ["Write a number between 1 and 9.", "Write a whole number.", ""]);
});

test("a field that must be filled in and a fraction are the browser's to hold", async () => {
  const form = await mount([{ name: "price", type: "number", required: true, step: "any" }]);
  const { type, required, step } = form.control("price").props;
  assert.deepEqual({ type, required, step }, { type: "number", required: true, step: "any" });
});
