# A method's result is grounded only when what went into it has a source

2026-12-17. Market readiness item 8a, the methods part.

## What was done

- **The operator rule, for built-in methods.** A method's result was grounded when its receiver or any argument was, so `doc.replace("limited", note)` with `note` unsourced left as `Grounded<String>`. Now the result is grounded only when the receiver and every argument that goes into the result are grounded or written in the program. Otherwise the sources end at each grounded input, recorded as the drop an operator's is (`grounded_coercion_sites`), so lowering calls the method on the plain values in both the interpreter and native code, and `@grounded_pure` refuses it. `return` of such a call where `Grounded<T>` is declared points at the value with no source (E0267, reworded from "this operand" to "this value").
- **Which arguments go into the result.** Item 8a asked for a decision per method. It is one rule, in `builtin_methods::argument_goes_into_result`, beside the method table it reads: an argument goes in when its type, or the type a function argument returns, is the result's type or the type of something the result holds. That makes `replace`, `join`, `unwrap_or`, `map` and `fold` take their arguments in, and `substring`, `contains`, `filter`, `starts_with` and the time and number methods' counts only choose. Three choosers have a type that matches and are named: `slice`'s bounds, and the key `get` and `remove` look up in a map.
- **The receiver always goes in**, as an operand does: `note.replace("NAME", doc)` is plain.

## Why this form

- A table of 153 method kinds, each marked by hand, was the alternative. It would be a second copy of what the signatures already say, and every new method would need an entry nobody is reminded to write. The type rule follows from the signature, and the named exceptions are the three places it is wrong.
- Counting every argument as going in (the strictest rule) would make `doc.substring(0, n)` plain for any `n` a program computes. That is no laundering: `n` chooses which part of a sourced text is kept.

## Not done, filed

- A name bound only to literals (`head = "Summary: "`, then `head + doc`) still does not count as written in the program, for operators and methods alike. The book says so, and the item stays open for it.

## Tested

- `grounded_method_arguments` (new, `corvid-driver`):
  - four programs that compiled before and are now refused with E0267, naming the value with no source;
  - seven that stay grounded;
  - the mixed call as ordinary code, and refused inside `@grounded_pure`;
  - the same program on the interpreter and as a built binary, giving the same text;
  - on the interpreter, the mixed value plain and the other with its sources.
- `grounded_operands` and `builtin_methods_e2e`, which hold the operator rule and the methods on grounded values, still pass.
- `docs/reference/errors.md` regenerated for E0267's new wording.
- Not tested: the full suite, which CI runs.
