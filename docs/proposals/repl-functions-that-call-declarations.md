# The REPL keeps a function that calls a declaration

**Status:** built 2026-12-02 (RC-1). No grammar change; REPL behavior only.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** "The REPL carries only a function whose body uses built-in operations" under the launch track's first-hour items in [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

A person exploring an app at the prompt binds a helper and uses it later:

```text
>>> tool send(to: String) -> String
>>> notify = fn (to: String) -> send(to)
`notify` is not kept for later turns: it calls `send`, and a function carried to a later turn may use only built-in operations yet
>>> notify("ops@example.com")
error: `notify` is not defined
```

Each turn runs in a turn agent whose parameters are the earlier turns' locals. A function value passed as a parameter would run its calls inside the later turn, but that turn's effect, approval and cost checks read only the turn's own body, not the body of a function it was handed. So today the REPL drops any function whose body calls a tool, prompt, agent or other declaration. That is the safe choice, but it means helpers that do something are lost after one turn.

## The design

A function that calls a declaration is carried **as its source**. Each later turn re-declares it at the start of its body, so every check that turn runs sees the function's calls. A turn that calls `notify` is checked as though the person had typed the lambda in that turn: its effects, its cost, and whether a call in it needs an approval. A lambda cannot hold an `approve`, so a lambda that calls a `dangerous` tool is refused where it is written, and a carried function whose tool has since become `dangerous` is refused in the turn that uses it, shown in the function's own text.

```text
>>> tool send(to: String) -> String
>>> notify = fn (to: String) -> send(to)
>>> notify("ops@example.com")
"sent"
```

The rules:

1. **Only a binding written as a lambda.** `name = fn (...) -> ...`, typed at the prompt, is carried as source. Its text is the lambda as typed. A function reached any other way (returned by a call, held in a record or list) and calling a declaration is still not kept, and the REPL says so.
2. **Captured values keep the values they had.** A lambda that reads a local captures its value when it is made. The carried source keeps that: each captured value is carried as a hidden parameter, and the re-declaration builds the function from those parameters:
   ```corvid
   __repl_make_notify = fn (domain: String) -> fn (to: String) -> send(to + domain)
   notify = __repl_make_notify(__repl_notify_domain)
   ```
   Rebinding `domain` in a later turn changes nothing the function sees, exactly as if it had been passed along as a value.
3. **Captured functions.** A captured function that uses only built-in operations is carried as its value, like any other captured value. Capturing a function that is itself carried as source is refused by name for now ("it captures `notify`, which is carried as its source"). Filed as the widening.
4. **Rebinding the name replaces it.** A later turn that assigns the same name replaces the carried source with the new binding, as rebinding any local does.
5. **Redeclared declarations.** The re-declaration is compiled against the session as it is now. If the person redefines `send`, the carried function calls the new `send`, as a function in a file would after an edit. If `send` is removed or its signature no longer fits, the turn reports the error in `notify`'s text, labelled as the carried `notify`.
6. **`:locals` shows it.** A source-carried function is listed with its type and the note "carried as its source".

## Alternatives considered

- **Carry the function's effect row in its type** (`(String) -> String uses send_mail`), so a later turn's checks read the effects from the parameter's type. This makes effects, approvals and costs visible through function types everywhere, which is a language feature in its own right: function types have no effect syntax today, and adding one is a shared-grammar change. It would also not fix the second problem: the closure names declarations by the IDs of the compile that made it, and those change when the session recompiles. Re-declaring from source sidesteps both, using what every turn already does.
- **Re-declare with late binding** (re-run `notify = fn (to) -> send(to + domain)` reading `domain` from the current turn). Simpler, but rebinding `domain` would silently change what `notify` does, which a person who saw `notify` work would not expect. Hidden capture parameters keep the value it was made with.
- **Turn the lambda into a named `agent` declaration.** Agents have different semantics: they're traced as agent calls, can carry annotations, and can't capture. Re-declaring the lambda keeps the person's code meaning what they typed.

## Across the tiers

- **AI:** a coding assistant driving the REPL over MCP keeps its helper functions between turns, under the same checks a person's turn gets; an assistant cannot use a carried function to reach a tool without the approval that tool needs.
- **Backend and frontend:** nothing changes outside the REPL; the session is a development tool.

## Slices

- [x] RC-1. Carry a lambda binding that calls a declaration as its source with frozen captures; re-declare it at the start of each later turn; rebinding replaces it; `:locals` shows it. Built 2026-12-02, with tests for a call in a later turn, frozen captures, rebinding, a changed declaration shown in the carried function's text, a tool that became `dangerous`, and a function that is not a lambda binding.

- [x] RC-2, 2026-12-03. A list, a record or an option of lambdas built at the prompt, such as `both = [fn (name: String) -> greet(name), fn (name: String) -> greet(name) + "!"]` or `handlers = Handlers(fn (name: String) -> greet(name), 2)`, is carried as its source the same way. The binding's whole right side is carried, not each function on its own: building it again makes the same value and calls nothing (`carried_function::builds_only`: lambdas, literals, list, option and record literals and record constructors only), and each later turn's checks see every call inside its lambdas. Its captures are every value any of its functions read (`carried_function::captured_in`). A list made by a call, or one holding a function read from another local, is still refused by name. Tests: `functions_in_a_list_an_option_or_a_record_built_at_the_prompt_are_carried`, `functions_in_a_carried_list_keep_the_values_they_captured` and `a_list_of_functions_made_by_a_call_is_not_kept`.

## Not in scope

- A function read from another local inside a carried list or record (`[f, fn ...]`): write it at the prompt instead.
- A function capturing another source-carried function (built since, as the widening).
- Effect rows in function types.

## As built (RC-1, 2026-12-02)

- A stored local is carried either as a parameter, as before, or as its source (`CarriedLambda`: the lambda text and its captures). Each capture is a hidden turn parameter, `__repl_<function>_<capture>`, and the turn agent starts with `__repl_make_<function> = fn (<captures>) -> <lambda>` and `<function> = __repl_make_<function>(...)`; with no captures, just `<function> = <lambda>`.
- What a function captured is what its body reads (`carried_function::captured`). A closure snapshots every local in scope, and the old check walked the whole snapshot.
- After a turn, only the person's own statements are committed: the re-declaration lines are skipped, and a carried function stays unless the turn bound its name again.
- An error in a re-declaration line is shown under `<carried `name`>` in the lambda's own text: the turn agent is now several layout pieces from one start, and the last piece that holds an offset places it.
