# The runner tables judge the program native code lowers

## What is wrong

Before lowering, native code rewrites the language's own types into ordinary records and sum types (`rewrite_types`): `Conflict<Row>`, `Response`, `JsonError`, `Ranked`, `Refused` and the rest. Lowering and the check of what native code runs both judge the program after that rewrite (`docs/proposals/the-native-check-judges-the-rewritten-program.md`).

Two readers still judged the program before it: the built server's route table (`route_runner::runner_routes`) and the job runner's table (`job_runner::runner_table`). So every rewritten type had to answer "native" a second time, to the `Program` question, or a built server refused, for example, an action that answers `Result<Move, Conflict<Move>>`. Each type rule carried two answers, and a new rewrite could open the gap again.

## The design

Each table clones the program, rewrites it with the same `rewrite_types`, and asks the JSON question of the rewritten item. What the table says and serves stays the program as the author wrote it:

- each refusal names the type as written;
- a form's fields and the plan for reading them come from the written types;
- how an error answers (`returned_error`) is read from the written types too.

- **An action** is judged on its rewritten agent: the agent's inputs and its answer.
- **A route** is judged on its rewritten handler agent: what it returns, and its `body` parameter. That is what lowering encodes and decodes (`lowering::route_main`). A route's own declared types are not compiled, so the rewrite does not visit them.
- **A job** is judged on its rewritten agent.

With every reader judging the rewritten program, the `Program` answers for rewritten types go: each such type answers "not native" to both questions. The one difference left is `TraceId`. Lowering can represent it, but a program that mentions it runs on the interpreter, because native code cannot replay yet.

## Alternatives

- **Rewrite the routes' declared types as well.** That would change the visitor in `corvid-ir`, which is shared with other sessions. It would also judge types lowering never reads: lowering reads the handler.
- **Keep two answers and add a test that they agree.** That holds the gap shut without closing it, and a new rewrite would still need two answers.

## Three tiers

- **Backend:** one judgement for each type, made where lowering makes it, so a built server serves what it compiles.
- **Interface and AI:** an action's form and an assistant's view of it read the written types, so nothing either tier sees changes.

## Proof

- **`a_json_route_that_returns_an_error_answers_its_status`** builds a server whose route answers `Result<Move, Conflict<Move>>`. With the second answers removed and the tables still reading the checked program, this test fails: the build refuses the route. With the tables judging the rewritten program, it passes.
- **The unit test of the type questions** now holds that each rewritten type is refused by both questions, and that `TraceId` is the one difference.
