// Headless-ish prototype components.
//
// These are SCAFFOLDS — admin panels, internal tools, quick demos — not
// a claim to polished product UI. They accept `className` so a design
// system can restyle them, and they render nothing bespoke beyond the
// contract's shape. Build product UI with the hooks directly; reach for
// these to stand something up fast.

import { useId, useRef, useState, type ReactNode } from "react";
import { CorvidError } from "@corvid-lang/client";
import { useCorvidAgent } from "../useCorvidAgent.js";

export interface FieldSpec {
  name: string;
  label?: string;
  /**
   * The control. Each gives its value as text: a checkbox `"true"` or
   * `"false"`, and `json` the JSON a person wrote, which the form has read
   * once, so that text that is not JSON is never sent.
   */
  type?: "text" | "number" | "checkbox" | "json";
  /** The values to choose from, in place of a box to write in. */
  options?: readonly string[];
  /** Whether it must be filled in. One that need not be gives `""`. */
  required?: boolean;
  /** `"any"` lets a number box take a fraction. */
  step?: number | "any";
  placeholder?: string;
  /** The least and the most a number box takes. */
  min?: number;
  max?: number;
  /** What the whole text must match, as HTML's `pattern`. Empty text is `required`'s to refuse. */
  pattern?: string;
  /** The keyboard a phone shows. */
  inputMode?: "decimal" | "numeric" | "text";
  /** What is said for a value outside `min`, `max` or `pattern`, in place of the browser's own words. */
  refused?: string;
  /** What is said for text that is no number, or no whole one, in a number box. */
  unreadable?: string;
}

export interface CorvidAgentFormProps<T> {
  /** Invoke the agent with the collected field values. */
  call: (values: Record<string, string>) => Promise<T>;
  /** The input fields to render. */
  fields: FieldSpec[];
  /** Render the successful result. Defaults to pretty-printed JSON. */
  renderResult?: (data: T) => ReactNode;
  /** Render a typed error. Defaults to the status + body. */
  renderError?: (error: CorvidError) => ReactNode;
  submitLabel?: string;
  className?: string;
}

/** An answer is wrapped, so a long one never makes the page wider. */
const WRAPPED = { whiteSpace: "pre-wrap", overflowWrap: "anywhere" } as const;

/** What a field holds before a person touches it. */
const untouched = (field: FieldSpec): string => (field.type === "checkbox" ? "false" : "");

function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

/**
 * Says the field's own sentence for what the browser refuses in its box. The
 * browser asks as the form is sent; the sentence is taken away as the box is
 * edited, since a box that holds one is refused whatever is in it.
 */
function sayWhy(box: HTMLInputElement, { refused, unreadable }: FieldSpec): void {
  const { badInput, stepMismatch, rangeUnderflow, rangeOverflow, patternMismatch } = box.validity;
  if (badInput || stepMismatch) box.setCustomValidity(unreadable ?? "");
  else if (rangeUnderflow || rangeOverflow || patternMismatch) box.setCustomValidity(refused ?? "");
}

/** The control of one field, which its label holds. */
function Control({ field, value, set, unreadable, sentence }: {
  field: FieldSpec;
  value: string;
  set: (value: string) => void;
  unreadable: boolean;
  /** The id of the sentence that says what is wrong with it. */
  sentence: string;
}): ReactNode {
  const { name, options, type = "text", required, step, placeholder, min, max, pattern, inputMode } = field;
  if (options) {
    return (
      <select name={name} required={required} value={value} onChange={(e) => set(e.target.value)}>
        <option value="">{required ? "Choose one" : "None"}</option>
        {options.map((option) => <option key={option} value={option}>{option}</option>)}
      </select>
    );
  }
  if (type === "checkbox") {
    return <input name={name} type="checkbox" checked={value === "true"} onChange={(e) => set(String(e.target.checked))} />;
  }
  if (type === "json") {
    return (
      <textarea name={name} required={required} placeholder={placeholder} value={value}
        aria-invalid={unreadable || undefined}
        aria-describedby={unreadable ? sentence : undefined} onChange={(e) => set(e.target.value)} />
    );
  }
  return (
    <input name={name} type={type} required={required} step={step} placeholder={placeholder} value={value}
      min={min} max={max} pattern={pattern} inputMode={inputMode}
      onInvalid={(e) => sayWhy(e.currentTarget, field)}
      onInput={(e) => e.currentTarget.setCustomValidity("")}
      onChange={(e) => set(e.target.value)} />
  );
}

/** A form that collects typed inputs and invokes an agent. */
export function CorvidAgentForm<T>(props: CorvidAgentFormProps<T>): ReactNode {
  const { call, fields, renderResult, renderError, submitLabel = "Run", className } = props;
  const [values, setValues] = useState<Record<string, string>>({});
  const [unreadable, setUnreadable] = useState<string[]>([]);
  const agent = useCorvidAgent(call);
  const id = useId();
  const form = useRef<HTMLFormElement>(null);

  return (
    <form
      ref={form}
      className={className}
      onSubmit={(e) => {
        e.preventDefault();
        const filled = Object.fromEntries(fields.map((f) => [f.name, values[f.name] ?? untouched(f)]));
        const wrong = fields.filter((f) => f.type === "json" && filled[f.name] !== "" && !isJson(filled[f.name]));
        setUnreadable(wrong.map((f) => f.name));
        if (wrong.length === 0) void agent.run(filled).catch(() => {});
        // The person is taken to the first box to correct.
        else (form.current?.elements.namedItem(wrong[0].name) as HTMLElement | null)?.focus();
      }}
    >
      {fields.map((f) => (
        <div key={f.name} style={{ margin: "6px 0" }}>
          <label style={{ display: "block" }}>
            <span style={{ display: "block", fontSize: 14 }}>{f.label ?? f.name}</span>
            <Control
              field={f}
              value={values[f.name] ?? untouched(f)}
              set={(value) => setValues((v) => ({ ...v, [f.name]: value }))}
              unreadable={unreadable.includes(f.name)}
              sentence={`${id}-${f.name}`}
            />
          </label>
          {/* Beside the label and not in it, where it would be part of the field's name. */}
          {unreadable.includes(f.name) && (
            <span id={`${id}-${f.name}`} role="alert">This is not JSON. Write a list as [1, 2] and text as "text".</span>
          )}
        </div>
      ))}
      <button type="submit" disabled={agent.loading}>
        {agent.loading ? "…" : submitLabel}
      </button>
      {agent.error &&
        (renderError ? (
          renderError(agent.error)
        ) : (
          <pre className="corvid-error" role="alert" style={WRAPPED}>
            {/* No status: the call failed here, so its body is no answer. */}
            {agent.error.status ? `${agent.error.status}: ${JSON.stringify(agent.error.body, null, 2)}` : agent.error.message}
          </pre>
        ))}
      {/* On the page, empty, before a result arrives, so its arrival is said. */}
      <div role="status">
        {agent.data != null &&
          (renderResult ? renderResult(agent.data) : <pre style={WRAPPED}>{JSON.stringify(agent.data, null, 2)}</pre>)}
      </div>
    </form>
  );
}
