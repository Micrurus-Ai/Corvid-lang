# Large values beside the trace

Status: proposed 2026-12-03. Backend only: no grammar, and no change to what a reader of a trace sees. Roadmap: "Large bytes in traces" (AI breadth, filed by MR-1).

## The problem

A run's trace holds every value the run took and returned, so replay can answer from it. A generated image or recording is held whole, base64 inside a JSON line:
- `draw` and `speak` record their media in `ModelResult.outputs`;
- an agent's `Bytes` result is in `RunCompleted.result`;
- a tool's `Bytes` arguments and results are in `ToolCall` and `ToolResult`.

A run that draws ten images writes about 13 MB of base64 into one file, and every reader parses all of it. That includes `corvid observe`, lineage, the OpenTelemetry export and replay. A served app recording each request (lineage L3) multiplies that by its traffic. `HttpExchange` already stores bodies by hash and size, and the same idea should hold for every large value.

## The design

Large values leave the trace file at the one place it is written and come back at the one place it is read, so nothing between the two changes.

- **Writing:** `JsonlTraceWriter` checks each event before appending it. Any JSON string longer than 64 KiB is written once to `<run_id>.values/<sha256>` beside the trace file, and the line holds a reference instead: `{"$corvid_value": "sha256:<hex>", "length": <n>}`. The same value written twice in a run is stored once.
- **Reading:** `read_events_from_path` replaces each reference with its value, after checking the file's SHA-256. A missing or altered value is an error naming the run and the hash, never a silent empty string.
- **What readers see:** because the rewrite happens only at the file boundary, every reader sees exactly the values the run had:
  - replay's exact matching of tool arguments and model inputs;
  - differential replay;
  - lineage, the OpenTelemetry export and `corvid observe`.
- **Escaping:** a program value that is itself an object whose only keys are `$corvid_value` and `length` is written wrapped as `{"$corvid_literal": ...}` and unwrapped on reading. A stored value therefore never reads back as anything other than what was written.
- **The sidecar directory:** the `traces:` sweep (L3b) deletes a run's `<run_id>.values/` directory with its `.jsonl` file. Copying a run means copying both, and `corvid replay` names the directory when it is missing.
- **Both tiers:** native code writes through the same `Tracer` and reads through the same `ReplaySource`, so it changes with no code of its own.

## The three tiers

- **Backend:** traces stay small enough to keep and to parse on every request of a media app, and replay still answers exactly.
- **Frontend:** nothing changes. Activity and timeline views read lineage, which no longer carries megabytes it never shows.
- **AI:** an assistant reading a run's trace or lineage gets its steps instead of pages of base64.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Replace only `Bytes` values | The trace sees JSON, where `Bytes` is a base64 string like any other, so the writer would need every event's type. A size rule covers bytes, long documents and model outputs alike, with no typing. |
| Store hash and size only, as `HttpExchange` does | Replay must give back the very bytes. A hash alone cannot. |
| One content-addressed store shared by all runs | Smaller when runs repeat values, but the sweep would need reference counting to know when a value is free. A directory per run is deleted with its run. |
| Compress the trace | Base64 of media barely compresses, and every reader still parses all of it. |

## Slices

- [x] LV-1 (built 2026-12-03). Writer and reader in `corvid-trace-schema` and `JsonlTraceWriter`: the 64 KiB rule, the reference, the escaping and hash-checked reading. Tests:
  - a run with a 1 MB `Bytes` result writes a small line and replays the same bytes on both tiers;
  - an altered sidecar value is refused naming the hash;
  - a program value shaped like a reference reads back as written.
- [x] LV-2 (2026-12-03). The `traces:` sweep and `corvid replay`: the directory goes with its run, and a missing one is named.

## Non-scope

- Sharing values between runs.
- Streaming a value to a reader without reading it into memory.
- Values inside `HttpExchange`, which already keeps only a hash and size.
