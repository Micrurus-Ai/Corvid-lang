# 2026-12-01: A tour topic ends with its own next step

**What shipped.**
- **A new catalog field:** `TourTopic::try_this: Option<TryThis>`, holding `says`, `input` and `shows`. `corvid tour --topic <name>` prints it after the demo loads, in place of the generic `:inspect` / `:cost` line.
- **The four topics people meet first have one.** Each is an edit the compiler refuses, so the guarantee becomes visible instead of a program that simply passes:

  | Topic | The edit | The compiler answers |
  | --- | --- | --- |
  | approve-gates | an agent calls the dangerous tool without `approve` | `E0101` |
  | cost-budgets | a third `classify` call passes the $0.10 budget | `E0250` |
  | dimensional-effects | a `human_required` tool is called under `@trust(autonomous)` | `E0250` |
  | grounded-values | a `Grounded<String>` is returned without the retrieval tool | `E0209` |

- **A test types each one in.** `tour_plays::each_written_next_step_makes_the_compiler_answer_as_promised` plays every topic that has a written step and types its `input` at the prompt. It then checks that the compiler answers with the `shows` code, and that the card printed the step in place of the generic line.

**Decisions.**
- **The expected code is part of the data.** Before, a suggestion could rot unseen when a diagnostic changed. Now a step that stops doing what it says fails the test.
- **The input is shown unindented,** exactly as it is typed, so it can be pasted at the prompt. Corvid is indentation-sensitive, so an indented copy would not parse.
- **The field is optional.** Topics without a written step keep the generated line, which is always true because it is named from the topic's own declarations.

**Across the tiers.** `TourTopic` is shared with the browser playground (`corvid-browser`), and the field serializes with it. The playground can offer the same step as a "try this" edit. `docs/meta/playground-examples-contract.md` documents the field for frontend development.
