# A built program takes any function for a prompt

Readiness item 334. It widens slice 2 of [function-calling prompts in native code](function-calling-prompts-in-native-code.md).

## The gap

A prompt may let the model call functions the program passes it. Under `corvid run` and `corvid serve`, any function value works: one named in the call, a lambda, or one held in a local, a field, a list or a parameter. A built program takes only the first two, and refuses the rest by name at build time:

```corvid
type Stock:
    sku: String
    on_hand: Int

calc stock_of(sku: String) -> Stock:
    return Stock(sku, 3)

prompt answer_shopper(question: String, look_up: (String) -> Stock) -> String:
    """Answer {question}. Call look_up with a product code."""

agent ask(question: String, look_up: (String) -> Stock) -> String:
    return answer_shopper(question, look_up)    # refused in a built program today

agent main() -> String:
    return ask("How many blue mugs are there?", stock_of)
```

The model is told each function's parameters by name: here, `look_up` takes `sku`. A function type, `(String) -> Stock`, has no names. The interpreter reads them from the function value itself, which remembers the declaration or lambda it came from. A native function value is a pointer to its code followed by its captured values, so it has no names to read. Today code generation reads the names from the call's argument, so the argument has to be a name or a lambda.

## The design

**A native function value can say what its parameters are called, as the interpreter's does.** Code generation already lowers every function a program uses as a value: each lambda, and each declaration taken as a value. For each one it now also emits a table row: the function's code address and its parameter names.

At a prompt call, the function table that slice 2 builds stops reading names from the argument. It asks the runtime for the names that belong to the value's code address, through one export, `corvid_function_parameter_names(code) -> names`.

- **Where the names come from is the interpreter's rule.** A lambda's parameters are named as written in it. A declaration's are named as declared. That is the closure value's `params` in `corvid-vm/src/value/cells.rs`.
- **The value's layout does not change.** Slot 0 is still the code pointer and the captured values follow it, so nothing else that makes, calls, copies or frees a function value changes.
- **The lookup runs only when a prompt is called with functions**, once per function per call. No other call pays for it.
- **A code address with no row is refused, never guessed.** Only a value code generation did not emit could have no row, so this would be a bug. The prompt fails with "a function given to `<prompt>` has no parameter names", where the interpreter can never fail this way. No row means no names, and the model cannot be told what to pass.

## Alternatives considered

- **Put the names inside every function value**, as a second slot holding a pointer to its names. This is simpler at the call: one load, no table. But every function value grows by a word, every capture moves along by one slot, and every piece of code that builds or reads one changes, to serve the one place that needs the names. That cost falls on every callback in every program.
- **Keep refusing, and tell the author to pass the function by name.** This is the narrowing slice 2 shipped. A helper agent that passes a prompt the functions it was given is ordinary code, so the narrowing stays a step, not the design.
- **Name the parameters `arg0`, `arg1`, and so on when the names are not known.** The model would then see different definitions from each engine. That is a silent degradation, which the rules forbid.

## How it serves all three tiers

- **Backend:** a built server runs the same conversation as `corvid serve` for any function an action passes on.
- **Interface:** nothing new. A page calling an action that uses such a prompt gets the same answer from either.
- **AI:** the model sees the same function definitions from both engines, whatever path brought the function to the prompt.

## Slices

1. Emit the table and the export, and switch the function table to read names through it. Remove the refusal for a function not passed by name or as a lambda. The test: `a_function_calling_prompt_runs_alike_on_both_engines` gains a program that passes a function through a parameter and one that passes it through a local. The same test compares answers and model calls.

## Out of scope

- A function-calling prompt inside a durable job (readiness 336, slice 3 of the parent proposal).
