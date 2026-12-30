# An action that takes a file is refused by name

Found by the interop session on Windows: `corvid build --target=server` refused a program whose action takes a record holding `Upload<Csv>` with "internal compiler error: the form has no plan: `Upload<<unknown>>` has no decode plan form". `corvid check` accepts the program.

## What neither server does yet

Before changing the words, the program was served with `corvid serve` to see whether the refusal's help line ("serve it with `corvid serve`") was true. It is not. `corvid serve` starts and lists `POST /actions/scan`, then refuses every request: a form sent with the file gets 415 ("expected application/json or application/x-www-form-urlencoded"), and JSON gets 400, naming the rule "a type with a JSON form (`Upload<<unknown>>` has none)". Both servers read an action's input as JSON or as a sent form's fields, and neither has a file to give it. A route that takes `body Upload<Format>` takes a file on both.

## What changed

- A built server refuses such an action before it draws the action's form, saying which input takes a file and where: "its input `new` takes a file in `sheet`, and an action does not take a file on either server yet; a route that takes `body Upload<Format>` does".
- Each refusal of `corvid build --target=server` now carries whether `corvid serve` runs what is refused (`route_runner::ServerRefusal`). The help line "serve it with `corvid serve`, which runs it as written" is given only where that is true. It used to say "which runs every route and action" under every refusal.

## Filed

- 786: an action takes a file, on both servers. `corvid serve`'s half is the interface and interpreter session's.
- `Upload<<unknown>>`, the name of `Upload<Csv>` in `corvid serve`'s refusal, and `corvid check` saying nothing of an action no server takes: the interface and interpreter session took both. The check warns, not refuses, because a route may call such an action from the program, which works under `corvid serve`.

## A narrowing this leaves

The refusal is of the whole program. A program whose route takes the file and passes it to such an action runs under `corvid serve`, and `corvid check` only warns for it, since nobody outside the program can call the action. `corvid build --target=server` refuses it, as it did before with the internal error. Added to 786: the built server should build such a program and answer the action's own address as `corvid serve` does.

## Tested

On macOS:
- `an_action_that_takes_a_file_is_refused_by_name` builds a server with the reporter's action. It failed before the change with the internal error; it holds the sentence the check will share, and that the refusal does not name `corvid serve`. It is a test of its own so the check, once it refuses first, does not hide the build's other refusals.
- `an_action_a_built_server_cannot_serve_yet_is_refused_at_build_by_name` now also holds that a refusal of what `corvid serve` runs still points to it.
- The rest of `native_routes`, the driver's library tests and the native code generator's library tests pass.
- `corvid serve` with the reporter's program, sent a file and sent JSON, by hand.

## Not tested

Windows and Linux, which CI runs.
