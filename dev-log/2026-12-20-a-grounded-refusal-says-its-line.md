# A grounded refusal says its line

Readiness item 12, in part: a native refusal names the agent and the line. Every other reason `corvid build` refuses a program already did; a grounded value used in a way native code does not build yet said only what the use was.

**What was wrong.** `unsupported_grounded_number_use` and `unsupported_grounded_option_use`, the code generator's lists of the grounded uses it does not build, answered with a sentence and nothing else. The build check (`native_ability`) passed the sentence on without a place, so the refusal named neither the agent nor the line, and the code generator's own refusal of the same use carried the span `0..0`, the start of the file.

**What.**

- `IrStmt::span` (new, `corvid-ir`) is where a statement is written, one arm for each kind of statement.
- Both lists answer with the use and where it is written: a declaration's span for a declared type, a statement's for a statement, and an expression's for an expression.
- A statement inside an `if`, a `while`, a `for` or an `atomic` block is judged with its own span. Before, the block was judged as part of the statement holding it, so a use three levels down would have been placed at the outer `if`.
- `native_ability` sets the refusal's place from that span, and the agent from the agent that holds it, so the refusal reads `… (in \`main\`, line 7)` as the others do.
- The code generator's refusal carries the span in place of `0..0`.

**Tested.**

- `corvid-cli/tests/build_names_the_line_of_a_grounded_use.rs` builds a program that reverses a list of grounded numbers inside an `if`, and asserts the refusal names `main` and line 7. It failed before the change ("cannot be built as native code yet" with no line) and passes after.
- `corvid-codegen-cl/tests/grounded_refusal_location.rs` asserts the code generator's answer points at the use inside the `if`.
- Run and passed: `cargo check --workspace --all-targets`, `corvid-codegen-cl --lib` (72), `corvid-ir --lib` (50), `corvid-driver` `native_ability` (28), `tables_grounded` and `native_prompt_json` (9), and the parity suite.

**Not tested.** A program with imports: its refusal names the agent but not the line, as every refusal does until the IR records which file an imported agent came from (the open half of item 12).

**Found.** The checker types the slot `items[g]` as `Grounded<Int>` when `g` is grounded, so `items[g] = 9`, a plain value stored through a grounded index, is a type error and not a native refusal. The slot holds a plain `Int`; only the choice of slot is grounded. Told to the session that owns the checker, which fixed it in #1080; this slice's tests use a refusal that stays.
