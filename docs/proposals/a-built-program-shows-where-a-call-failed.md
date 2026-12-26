# A built program shows where a call failed

**Status:** proposed 2026-12-26. Readiness item 551 (filed by Desktop from #1417).

## What is missing

When a call to a tool, a connector or a model fails and nothing catches it, the interpreter stops the program with the failure and its place in the source:

```text
error: tool `http` failed: URL `http://other.example.org/status` is refused: host `other.example.org` is not in this project's `[http] allow` allowlist ([api.example.com]). Add it to the list or change the request URL.
  --> src/main.cor:16:12
   |
16 |     page = fetch(url)
   |            ^^^^^^^^^^
```

A built program prints one line, with another opening and no place:

```text
corvid: `fetch`: tool `http` failed: URL `http://other.example.org/status` is refused: ...
```

The same program says the same thing in two ways depending on where it runs. The built program's line also hides which line of the source failed, which matters most in a binary that runs where nobody is watching.

## Design

**The place is worked out when the program is built, by the interpreter's own rule.**

1. **One rule for the lines.** The part of `corvid-driver/src/run_error.rs` that turns a file name, its source and a span into the `-->` line, the source line and the caret moves to a pure function, `corvid_ast::place_lines(shown_path, source, span) -> Option<String>`. The interpreter's `render_run_error` calls it. Nothing it prints changes.
2. **Each call site carries its place.** When the driver builds a program, it already has each file's source and the path the developer named, as the interpreter does (`IrFile::agent_sources` for an imported module). Code generation asks `place_lines` for the span of each runtime call (a tool, a connector operation, a prompt) and emits the answer as a static string beside the call. It passes a pointer to it, as a prompt call already passes its span (`call_start`, `call_end`).
3. **The runtime prints what the interpreter prints.** A failure no `try` catches stops the program with `error: <the failure>` and then the place's lines, the interpreter's opening and words. The failure's own sentence is unchanged; it was already the same on both engines. A failure a `try` catches is unchanged: its `Failure` value holds the same call and message as before.

So a built program shows the place without its source beside it: the lines were written when it was built, from the source it was built from.

**What goes into the binary.**

- **The path is the project's own, never the build machine's.** The place names the file relative to the project root (the directory holding `corvid.toml`, or the source's own directory when there is none): `src/main.cor`, as `corvid run src/main.cor` shows it. An absolute path would make two builds of the same project on two machines differ, and would put the builder's home directory into every binary. The test asserts that no absolute path is in the printed place. The reproducible-build check would also catch one.
- **The source line is the author's own text.** Each call site's line is embedded as written, as the interpreter shows it. A line holding a string literal is shown the same on both engines. A value held as a `Secret` is never a literal in the source, so no secret reaches the binary this way. A key pasted into source as a plain string literal is already in the binary as that literal, and already shown by the interpreter's place. Showing the line adds nothing new for it to leak.

## Alternatives

- **The binary prints a marker, and `corvid run` renders it from the source.** That is one rule, but only under `corvid run`. A binary started on its own, which is how a built program is deployed, would still show no place. Rejected.
- **Embed the whole source in the binary and render at run time.** It is the same output, but it puts every line of the program, comments included, into every binary, and it needs the renderer in the runtime. Rejected: only the lines of the call sites are needed, and they are known when the program is built.
- **Show `file:line:column` only, without the source line.** It is smaller, but it is not what the interpreter prints, and the two would still differ. Rejected.

## All three tiers

- **Backend:** a built server's route that calls a failing connector logs the same lines as `corvid serve`. A route answers its caller as before: the place is for the operator, never sent to the client.
- **Interface:** nothing changes for a page.
- **AI:** an assistant reading a run's failure (the trace, the activity panel) sees the failure as before. The place is printed for the person running the program, not added to what an assistant receives.

## Stability

What a correct program does is unchanged. What a built program prints when it stops on an uncaught failure changes: `corvid: \`fetch\`: ...` becomes `error: ...` plus the place. That gets a release-notes heading. A script that reads a built program's last stderr line for the failure still finds the failure's own sentence on the `error:` line.

## Slices

- [ ] Runtime calls (tools, connectors, MCP):
  - `place_lines`, used by the interpreter;
  - code generation's static place at each runtime call (`ProgramSources::place_of`, the interpreter's rule);
  - the runtime's stop lines;
  - un-ignoring #1417's `a_refused_request_is_reported_in_the_same_lines_on_both_engines`;
  - a test that a failing call, uncaught, prints the same lines on both engines, with a project-relative path.
- [ ] Prompt calls: a call through `corvid_prompt_call_typed` (every prompt that answers whole, functions and repairs included) passes its place, and `outage::shown_at` is the one rule for tool calls and prompts alike. Streamed prompts (`corvid_prompt_stream_open`) and a citation check's failure still print their old line until a later slice.
- [ ] The other runtime-owned calls that stop with ``corvid: `<call>`: ...``: table reads and writes, and atomic blocks.

## Out of scope

- Failures that are not a call: a checked arithmetic overflow, an index past the end. Those already stop a built program by their own rule. Whether they show a place too is a separate item, filed with this slice if they differ.
