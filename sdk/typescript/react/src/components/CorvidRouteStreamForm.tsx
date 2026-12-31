import type { ReactNode } from "react";
import type { RouteStream } from "@corvid-lang/client";
import { useCorvidRouteStream } from "../useCorvidRouteStream.js";
import { CorvidAgentForm, type FieldSpec } from "./CorvidAgentForm.js";

export interface CorvidRouteStreamFormProps<Item> {
  className?: string;
  fields: FieldSpec[];
  call: (values: Record<string, string>) => RouteStream<Item>;
  renderChunk?: (chunk: Item) => ReactNode;
  submitLabel?: string;
}

/** Starter form for a streaming action. A retry is always an explicit new submission. */
export function CorvidRouteStreamForm<Item>({
  fields, call, className, submitLabel, renderChunk = item => typeof item === "string" ? item : JSON.stringify(item),
}: CorvidRouteStreamFormProps<Item>): ReactNode {
  const stream = useCorvidRouteStream(call);
  return (
    <div className={className}>
      <CorvidAgentForm fields={fields} call={stream.start} submitLabel={submitLabel} />
      {stream.status === "streaming" && <button type="button" onClick={stream.cancel}>Stop reading</button>}
      {stream.error && <p role="alert">{"detail" in stream.error ? stream.error.detail : stream.error.message}</p>}
      {stream.status === "interrupted" && (
        <p role="status">Connection lost. Check the action outcome before submitting again.</p>
      )}
      <ol aria-live="polite" style={{ overflowWrap: "anywhere" }}>{stream.chunks.map((chunk, index) => <li key={index}>{renderChunk(chunk)}</li>)}</ol>
    </div>
  );
}
