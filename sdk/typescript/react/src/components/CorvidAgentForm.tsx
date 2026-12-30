// Headless-ish prototype components.
//
// These are SCAFFOLDS — admin panels, internal tools, quick demos — not
// a claim to polished product UI. They accept `className` so a design
// system can restyle them, and they render nothing bespoke beyond the
// contract's shape. Build product UI with the hooks directly; reach for
// these to stand something up fast.

import { useState, type ReactNode } from "react";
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

/** The control of one field, which its label holds. */
function Control({ field, value, set, unreadable }: {
  field: FieldSpec;
  value: string;
  set: (value: string) => void;
  unreadable: boolean;
}): ReactNode {
  const { name, options, type = "text", required, step, placeholder } = field;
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
        aria-invalid={unreadable || undefined} onChange={(e) => set(e.target.value)} />
    );
  }
  return (
    <input name={name} type={type} required={required} step={step} placeholder={placeholder} value={value}
      onChange={(e) => set(e.target.value)} />
  );
}

/** A form that collects typed inputs and invokes an agent. */
export function CorvidAgentForm<T>(props: CorvidAgentFormProps<T>): ReactNode {
  const { call, fields, renderResult, renderError, submitLabel = "Run", className } = props;
  const [values, setValues] = useState<Record<string, string>>({});
  const [unreadable, setUnreadable] = useState<string[]>([]);
  const agent = useCorvidAgent(call);

  return (
    <form
      className={className}
      onSubmit={(e) => {
        e.preventDefault();
        const filled = Object.fromEntries(fields.map((f) => [f.name, values[f.name] ?? untouched(f)]));
        const wrong = fields.filter((f) => f.type === "json" && filled[f.name] !== "" && !isJson(filled[f.name]));
        setUnreadable(wrong.map((f) => f.name));
        if (wrong.length === 0) void agent.run(filled).catch(() => {});
      }}
    >
      {fields.map((f) => (
        <label key={f.name} style={{ display: "block", margin: "6px 0" }}>
          <span style={{ display: "block", fontSize: 12, opacity: 0.7 }}>{f.label ?? f.name}</span>
          <Control
            field={f}
            value={values[f.name] ?? untouched(f)}
            set={(value) => setValues((v) => ({ ...v, [f.name]: value }))}
            unreadable={unreadable.includes(f.name)}
          />
          {unreadable.includes(f.name) && <span role="alert">This is not JSON. Write a list as [1, 2] and text as "text".</span>}
        </label>
      ))}
      <button type="submit" disabled={agent.loading}>
        {agent.loading ? "…" : submitLabel}
      </button>
      {agent.error &&
        (renderError ? (
          renderError(agent.error)
        ) : (
          <pre className="corvid-error" role="alert">
            {/* No status: the call failed here, so its body is no answer. */}
            {agent.error.status ? `${agent.error.status}: ${JSON.stringify(agent.error.body, null, 2)}` : agent.error.message}
          </pre>
        ))}
      {agent.data != null &&
        (renderResult ? renderResult(agent.data) : <pre>{JSON.stringify(agent.data, null, 2)}</pre>)}
    </form>
  );
}
