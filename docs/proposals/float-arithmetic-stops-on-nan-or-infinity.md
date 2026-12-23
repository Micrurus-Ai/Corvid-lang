# `Float` arithmetic stops on NaN or an infinity

Status: Proposed 2026-12-23; waiting for the owner's written approval (a change to what a correct program computes). The owner placed this before the January launch.

Readiness item 317. It is the arithmetic half of one rule whose reading half is [text never reads as NaN or an infinity](text-never-reads-as-nan-or-infinity.md) (item 243, #1223): **a `Float` in a Corvid program is always a finite number.** 243 shut the doors NaN came in by; this shuts the one place a program makes it.

## The problem

```corvid
traces: none

type Rating:
    product: String
    stars: Int

prompt explain_score(product: String, average: Float) -> String:
    """
    In one sentence, tell the seller what an average of {average} stars out of 5 means for {product}.
    """

calc average_stars(ratings: List<Rating>) -> Float:
    total = 0.0
    for rating in ratings:
        total = total + rating.stars.to_float()
    return total / ratings.length().to_float()

action review_product(product: String, ratings: List<Rating>) -> String requires anyone:
    average = average_stars(ratings)
    if average < 2.0:
        return "Hidden from search: " + product
    return explain_score(product, average)
```

A product with no ratings yet divides `0.0` by `0.0`. On `corvid run`, `corvid serve` and a built program alike, that is NaN, and nothing says so:

| Where the NaN goes | What happens |
| --- | --- |
| `average < 2.0` | false, as every comparison with NaN is, so a product nobody has rated passes the check meant for badly rated ones |
| `explain_score(product, average)` | the prompt is sent with `null` where the number was (`number_text::float_json`, `crates/corvid-runtime/src/number_text.rs:34`), so the model is asked about an average of "null stars" and answers something |
| an action that returned `average` itself | the answer cannot be written: the public JSON writer refuses it ("the Float NaN has no JSON form"), far from the line that made it |
| a page that shows `average.to_string()` | the person reads `NaN` (`float_to_string`, `number_text.rs:19`) |

The same holds for `1.0 / 0.0` (an infinity), `1e308 * 10.0` (an infinity), an infinity less itself, `x % 0.0` (NaN) and `(-1.0).pow(0.5)` (NaN). Both engines follow the IEEE rules on purpose:

- the interpreter's `float_arith` (`crates/corvid-vm/src/interp/expr.rs:150`) computes `a / b` and says in a comment that NaN propagation is "the platform's safety story for floats";
- native code emits a plain `fadd`, `fsub`, `fmul` and `fdiv` (`crates/corvid-codegen-cl/src/lowering/expr/binop.rs:81`), and says Floats "follow IEEE 754 — no trap";
- `Float.pow` is `powf` (`crates/corvid-runtime/src/number_methods.rs:16`), so `10.0.pow(400.0)` is an infinity, and the parity test holds that answer (`crates/corvid-codegen-cl/tests/parity/number_methods.rs:22`);
- the book promises it: "division by zero gives a signed infinity ... Zero divided by zero gives NaN" (`docs/book/05-types.md:141`).

That choice was made on Day 22 of the native compiler (`docs/archive/dev-log.md:19455`), when the interpreter's trap on `Float` division by zero was removed "as a consistency fix", on the grounds that "Corvid's safety story focuses on effects/approvals/grounding/citations, not arithmetic". The language has since gone the other way everywhere else: `Int` arithmetic is checked, `Decimal` traps instead of rounding, `sqrt` of a negative number stops ("a silent NaN would poison downstream arithmetic", `number_methods.rs:40`), `floor`, `ceil`, `round` and `to_int_truncated` stop on NaN, `to_decimal` refuses NaN and infinities, an embedding with a number that is not finite is refused (`crates/corvid-runtime/src/embedding_column.rs:53`), and since 243 no text reads as NaN. `Float` arithmetic is the last silent place, and it is the one a program reaches most often.

## The design

**Every `Float` operation whose exact answer is not a finite `Float` stops the run with a sentence naming the operation and its values, as `Int` overflow does, on the interpreter and in native code alike.**

Because every other door is already shut, every `Float` a program holds is finite. From finite operands, an operation can fail in exactly these ways, and in no other:

| Operation | Fails when | The run stops with |
| --- | --- | --- |
| `a + b`, `a - b`, `a * b`, `a / b` | the answer is past the largest `Float` | ``Float overflow: `1e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)`` |
| `a / b` | `b` is zero (`0.0 / 0.0` included) | ``division by zero: `1.0 / 0.0` `` |
| `a % b` | `b` is zero | ``modulo by zero: `5.5 % 0.0` `` |
| `a.pow(b)` | `a` is negative and `b` is not a whole number | ``pow() of a negative number to a fractional power has no real answer: `(-1.0).pow(0.5)` `` |
| `a.pow(b)` | `a` is zero and `b` is negative | ``pow() of zero to a negative power is division by zero: `0.0.pow(-1.0)` `` |
| `a.pow(b)` | the answer is past the largest `Float` | ``pow() overflows: `10.0.pow(400.0)` does not fit in a Float`` |

- **The first words are `Int`'s.** "division by zero" and "modulo by zero" are the words an `Int` stops with (`IntArithFault::describe`, `crates/corvid-ast/src/int_arith.rs:22`), and "pow() overflows: ... does not fit" is `Int.pow`'s (`number_methods.rs:30`). A program, a person and a test that know one know the other.
- **The values are written as JSON writes a `Float`** (`number_text::float_json`): `1e308`, `10.0`, `0.1`. `to_string()` writes `1e308` as 309 digits, which would make the sentence unreadable. An `Int` operand promoted to `Float` (`10 * 1e308`) is shown as the `Float` it became (`10.0`).
- **The prefix and the place are those of every arithmetic stop.** The interpreter prints `error: arithmetic error: division by zero: `1.0 / 0.0`` with the file, line and column and the line marked (`crates/corvid-driver/src/run_error.rs:16`); a built program prints `corvid: runtime error: division by zero: `1.0 / 0.0`, at line 7` (`corvid_runtime_fail`, `crates/corvid-runtime/src/ffi_bridge/outage.rs:300`). A server answers a handler that stopped as it answers an `Int` overflow today.
- **Unary minus, `abs`, `min`, `max`, `floor`, `ceil`, `round` and `Int.to_float()` never fail** from finite operands (`floor` and friends keep their own stop for a value past the `Int` range). `sqrt` keeps its stop for a negative number.
- **A result too small to tell from zero is not a failure.** `1e-200 * 1e-200` is `0.0`, as `0.1 + 0.2` is `0.30000000000000004`: rounding, which a `Float` always does. [A `Float` too small to hold is refused](a-float-too-small-to-hold-is-refused.md) is about text a person wrote meaning a number that is not zero; arithmetic that rounds toward zero is not that. See the owner's question 3.
- **`-0.0` stays.** It is finite, and `1.0 / -0.0` stops as division by zero like `1.0 / 0.0`.

### One function for both engines

`corvid-ast` gains `float_arith.rs` beside `int_arith.rs`: `checked_float_arith(op, a, b) -> Option<Result<f64, FloatArithFault>>` and `FloatArithFault::sentence(op, a, b) -> String`. The interpreter's `float_arith` calls it, as `int_arith` calls `checked_int_arith` (`expr.rs:127`); the checker can fold constant `Float` arithmetic with it (see [Stability](#stability)); and native code calls its sentence on the failing path. `float_pow` in `number_methods` becomes `Result<f64, String>`, as `float_sqrt` and `int_pow` already are, and both engines already call it. One rule, one set of sentences, written once.

The check is the IEEE answer followed by one test: if the result is finite, it is the answer; if not, the fault is division or modulo by zero when the divisor is zero, and overflow otherwise. No operation's finite answer changes by a single bit.

### What a program that means to divide by zero writes

It says what it means, in its own code, where every tier can read it:

```corvid
calc average_stars(ratings: List<Rating>) -> Option<Float>:
    if ratings.length() == 0:
        return None
    total = 0.0
    for rating in ratings:
        total = total + rating.stars.to_float()
    return Some(total / ratings.length().to_float())
```

`None` is what "no average yet" is: a page shows an empty cell, JSON writes `null` on purpose, a prompt can say "no ratings yet", and an assistant sees an absent value, not a number that is not one. When the zero comes from an action's input, a `where` refinement on that input (`count: Int where count > 0`) refuses it at the door, for the form, the backend call and an assistant's call alike, before any arithmetic runs.

## Alternatives considered

1. **Keep IEEE.** Every mainstream language does, and it is fastest. But NaN passes every comparison as false, which is the failure a language for the hardest work removes, and in Corvid it surfaces in the worst places: a check that passes when it should not, a prompt that shows a model `null`, a JSON answer that cannot be written. The language already stops on `sqrt(-4)` for exactly this reason; keeping `0.0 / 0.0` silent is inconsistent. Rejected under "loud failures" and [Make what you find stronger](../../AGENTS.md#make-what-you-find-stronger).
2. **An opt-in or opt-out** (`@ieee_floats` on an agent, or `checked` arithmetic only where written). `@wrapping` exists for `Int`, but it serves a real need (hashes, checksums) and gives a defined answer. A NaN has no use a program has shown that `Option` does not serve better, and an opt-out is a second spelling for arithmetic, against "one obvious way". If numeric code (a simulation that relies on infinities, say) shows a need, an attribute can be added then, with that program as its proof. Rejected for now, and not designed out.
3. **NaN as a typed `Option`** (`a / b` returns `Option<Float>`, or `Result`). It makes every division in every program carry an unwrap for a case most divisions cannot reach, and overflow on `+` would need the same, so `a + b * c` becomes three unwraps. `Int` does not do this; it stops. Rejected: noise on the common case, against "the common case is the shortest".
4. **Check once at the end of an expression or a statement**, not after each operation. Wrong answers: an infinity can turn finite before the end (`1.0 / (1.0 / 0.0)` is `0.0`), and a NaN disappears into a comparison (`0.0 / 0.0 > 1.0` is a plain `false`). A check that misses those is the silent failure this removes. Rejected.
5. **The processor's sticky exception flags** (read the floating-point status once per statement). The flags are shared with every Rust function the runtime calls, Cranelift gives no access to them, and they say that something overflowed, not which operation or with what values. Rejected.
6. **Stop on NaN only and keep infinities.** An infinity is as unwritable as NaN (no JSON form, no `Decimal`, no place in a form), and `inf - inf` is NaN one line later, far from its cause. Rejected: half a fix.

The chosen form makes `Float` follow the rule `Int` and `Decimal` already follow, changes no finite answer, changes no signature, and adds no syntax.

## Three tiers

- **Backend.** One rule across `Int`, `Decimal` and `Float`: arithmetic gives the answer or stops at the line with a sentence. A server, a job and a script stop where the mistake is, not where the answer is written. Because no `Float` can be NaN, `==` on `Float` is reflexive and every comparison is total, so sorting, de-duplicating and ranking by a `Float` never meet a value that compares false with everything.
- **Interface.** A page never shows `NaN` or `inf`. A form's number field already refuses them (243 and before); now no computed value can produce them either. An author who meant "no value" writes `Option`, which a page shows as an empty cell.
- **AI.** A model's typed `Float` answer is JSON and was always finite; a value computed from it now stops at the line that broke it instead of reaching the next prompt as `null`. An assistant calling an action whose arithmetic fails gets the same stop a person's call gets; when the bad number is the assistant's own input, the `where` refinement on the input tells it which field and why, so it can send a better one. A score the runtime computes (cosine similarity, a reranker's score) is finite already or refused by name (see [Model numbers](#tensors-embeddings-and-model-numbers)).

## How native code runs it

After each `fadd`, `fsub`, `fmul` and `fdiv` on `F64`, one test: `fabs(result) < +inf`, an ordered compare, which is false for NaN and for both infinities. On a failure it branches to a cold block that calls a new export, `corvid_runtime_float_fail(op, left, right, line)`, which writes the sentence through `FloatArithFault::sentence` and stops as `corvid_runtime_fail` does (`outage.rs:300`). The existing `fail_if` and `stop` helpers (`crates/corvid-codegen-cl/src/lowering/expr/overflow.rs:99`, `:136`) already build this shape for `Int`; the only difference is that the failing block passes the two operands, because the sentence names them.

In a library (a `cdylib` or `staticlib`), the failure is held, not a stop, as an `Int` overflow is (`corvid_library_arithmetic_failed`, `outage.rs:278`): the build plan names `Float` arithmetic as an operation that can fail, and the test the plan places after the statement unwinds before the result is used.

**Native `%` must change first, whatever is decided here.** Cranelift has no `frem`, so native code computes `a - trunc(a / b) * b` (`binop.rs:86`), while the interpreter uses Rust's `%`, which is exact. They disagree today on finite numbers: worked by hand (not run), `1e17 % 3.0` is `1.0` on the interpreter and `0.0` in native code, because `1e17 / 3.0` is rounded before it is truncated; and `1e308 % 1e-10` overflows in the division, so native code would give minus infinity where the exact answer is finite and small. Under this proposal the native one would then stop where the interpreter gives an answer. Native `%` on `Float` calls a runtime export that uses Rust's `%` (the same function the interpreter calls), filed as its own fix ahead of slice 1.

**Cost.** Each checked operation adds two instructions and a branch that is almost never taken: an `andpd` with a constant mask (the absolute value) and a `ucomisd` against infinity, then a conditional jump. The test reads the result but nothing waits on it, so it is off the path the next operation depends on; on a modern core that is close to free in ordinary code and a few cycles per operation in a tight numeric loop. That is an estimate, not a measurement. Slice 1 measures it: a loop of a million multiply-adds and a ten-thousand-element dot product, run before and after on the same machine, reported with the machine, the number of runs and the date, and the result goes in this proposal. Cranelift does not vectorize, so the check blocks no vectorization native code does today. The same check every operation is the only one that is right (alternative 4); if a measured loop shows a real cost, the compiler can later skip the check where it can prove an operation finite (adding two values both known to be bounded), without changing what any program computes.

The browser build (`corvid build --target=wasm`, a preview) emits `F64Add` and friends the same way (`crates/corvid-codegen-wasm/src/lib.rs:1501`); it gets the same test after each operation, calling the page's existing trap path, in slice 3.

## Tensors, embeddings and model numbers

The rule is "a `Float` a program holds is finite", so every place a `Float` reaches a program from a number the runtime made is held to it too:

| Where | Today | Proposed |
| --- | --- | --- |
| `Table.nearest` cosine similarity (`crates/corvid-runtime/src/tables/nearest.rs:10`) | refuses a zero vector by name; the score is finite | unchanged |
| The RAG index's cosine similarity (`crates/corvid-runtime/src/rag/index.rs:326`) | its own second copy, which scores a zero vector and vectors of different lengths as `0.0` silently | calls `tables::cosine_similarity`, the one function, and refuses as it does ([Single source of truth](../../AGENTS.md#single-source-of-truth)) |
| `Tensor.float32(values, shape)` (`crates/corvid-models/src/tensor.rs:61`) | narrows each `Float` with `as f32`, so `1e39` becomes an infinity | refuses a value past the largest `Float32` by name, as `Tensor.int32` already refuses an `Int` past `Int32` |
| A local ONNX model's tensor output (`crates/corvid-models/src/onnx_runtime.rs:151`) | copied as it is, NaN and infinities included, and `to_list()` hands them to the program | a non-finite element is an unusable reply, as a reranker's non-finite score already is (`crates/corvid-models/src/reranker.rs:132`), so `try` can retry or catch it |
| A model's typed answer, an embedding from a provider, `random_float()`, `Decimal.to_float()`, `confidence()` | finite: JSON has no NaN, the embedder refuses non-finite vectors (`crates/corvid-runtime/src/rag.rs:34`) | unchanged |

A NaN that is legitimate inside a model (a log-probability of minus infinity, a masked score) stays inside the model's own computation; what is refused is handing it to the program as a `Float`.

## Replay and budgets

- **Replay** re-runs a program's arithmetic, so it follows the rule of the release replaying. A trace recorded before this change, from a run that made a NaN and went on, now stops at the line that made it, and replay reports the divergence there. That is the honest answer: the recorded run computed a value Corvid no longer gives. Traces themselves are unchanged and still read: JSON never held a NaN (it was written `null`).
- **`@deterministic` and replay stay deterministic**: the check is a pure function of the operands.
- **Budgets.** A cost the runtime computes is checked finite already (`crates/corvid-runtime/src/models.rs:780`). A budget a program computes can no longer be NaN, which matters because a NaN limit passes every `spent > limit` test as false. See also the job-loop spend limit under [Found while writing this](#found-while-writing-this).

## Stability

Under [What may change](../stability.md), this is a **change of meaning**, the rarest kind: a program that computes `1.0 / 0.0` or `10.0.pow(400.0)` today gets an infinity, and the book promises it (`docs/book/05-types.md:141`); after this change the run stops. So:

- **The owner approves it in writing**, on this proposal, before it is built.
- **Run against this repository's programs.** A search on 2026-12-23 (`git grep` for a literal `/ 0.0`, `% 0.0` and `.pow(` in every `.cor` file of the examples, the recipes, the corpus and the book) found none. That is a search, not a run: slice 1 runs every example, recipe and reference application on both engines and lists here what stops, before approval is acted on. The tests that change are known: `parity/float.rs` (`float_div_by_zero_is_infinity_not_trap`, `nan_inequality_is_true`, and the `inf` in `scalars_to_string_alike`), `parity/entry.rs` (`float_return_nan_round_trips`) and `parity/number_methods.rs` (`10.0.pow(400.0)` written as `inf`).
- **A warning in the release before, where the compiler can see the code.** It can see only arithmetic written entirely as constants (`1.0 / 0.0`, `1e308 * 10.0`, `x / 0.0` with a literal zero divisor), which the checker can fold with `checked_float_arith` as it folds `Int` constants (`crates/corvid-types/src/checker/constant_int.rs`). It cannot see a divisor or a product known only at run time, which is nearly every real case. Recommended: in the release that ships the stop, constant cases get a warning (not yet an error, since a program that compiled must keep compiling for two releases), and the run stops at run time in every case; the warning becomes an error after the stability page's period. A warning-only release first would delay the fix past the launch while warning about almost none of the affected code; the owner decides (question 2).
- **Release notes**, `docs/releases/next-float-arithmetic-stops-on-nan-or-infinity.md`, under "What changed meaning":

> ### `Float` arithmetic stops instead of making NaN or an infinity
>
> `1.0 / 0.0` was an infinity, `0.0 / 0.0` and `5.5 % 0.0` were NaN, `1e308 * 10.0` and `10.0.pow(400.0)` were infinities, and `(-1.0).pow(0.5)` was NaN. Each now stops the run at its line, on `corvid run`, `corvid serve` and a built program alike, with a sentence naming the operation and its values, such as ``division by zero: `1.0 / 0.0` `` or ``Float overflow: `1e308 * 10.0` does not fit in a Float``. Every finite answer is exactly as before. Constant arithmetic that can only stop, such as `1.0 / 0.0`, is also a compile-time warning.
>
> **What to do:** where a divisor can be zero, check it first and say what the answer is then, for example `None` for "no average yet". Where it comes from an action's input, refuse it at the input with `where count > 0`.

## Slices

0. **Native `%` on `Float` computes what the interpreter does**, through one runtime function, with a both-engine test of `1e17 % 3.0`, `-7.5 % 2.0` and `1e308 % 1e-10`. A fix, not a change of meaning; it can ship before approval.
1. **The stop, on both engines.** `checked_float_arith` and `FloatArithFault` in `corvid-ast`; the interpreter's `float_arith` and `float_pow` call them; native code tests each result and calls `corvid_runtime_float_fail`; a library holds the failure. One both-engine test runs each row of the design table on `corvid run` and as a built binary and compares the sentence, and the line; the parity tests above change; the benchmark is run and recorded; the book's paragraph, `functions.md` and the release note are written; a learnings entry.
2. **The checker folds constant `Float` arithmetic** with the same function, and warns on a constant expression that can only stop, with its own warning code.
3. **The doors the runtime opens**: `Tensor.float32` refuses a value past `Float32`; an ONNX model's non-finite output is an unusable reply; the RAG index calls the one cosine similarity. The browser build tests each operation.

## Out of scope

- **An infinity or NaN constant** (`Float.infinity`, `Float.nan`). There are none today (`docs/reference/functions.md` lists no constants on `Float`) and none are added. "No limit" is an `Option`, as 243 says.
- **Names for the `Float` range** (`Float.max`, `Float.epsilon`). Useful for numeric code, but a separate decision.
- **Naming the values in `Int`'s sentences** (`integer overflow: `9223372036854775807 + 1``). Consistent with this, and a change to what a user reads, not what a program computes; filed as a follow-up.
- **Arithmetic the runtime does in Rust** (a cost from token counts, a confidence it composes). Those are checked where they are made, as `models.rs` checks a price.

## Found while writing this

Filed as readiness items in the pull request that takes this up, each with its own test:

1. **Native `%` on `Float` gives different answers from the interpreter** for finite numbers (slice 0 above).
2. **The RAG index has its own copy of cosine similarity** (`rag/index.rs:326`) that scores a zero vector, and two vectors of different lengths, as `0.0` where `tables::cosine_similarity` refuses them by name.
3. **`Tensor.float32` narrows past the largest `Float32` to an infinity** (`tensor.rs:61`), where `Tensor.int32` refuses.
4. **A local ONNX model's output reaches the program unchecked** (`onnx_runtime.rs:151`).
5. **A job loop's spend limit that is negative, NaN or infinite is dropped and the loop runs with no spend limit** (`crates/corvid-runtime/src/queue/loops.rs:27`), and a job's budget that is not a positive finite number becomes `0.0` (`queue/enqueue.rs:128`). A limit the source declared silently becomes no limit, against [No hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy); it should be refused by name.
6. **A `Float` past the `Int` range is told two ways.** `1e300.floor()` stops on the interpreter with "type mismatch: expected `a Float within Int range for `floor``, got ``1000…0``" (a type mismatch it is not, with the 301-digit number, `expr.rs:442`), and in native code with "expected a finite Float within Int range" (`outage.rs:289`). One sentence, from one place, naming the method and the value.
7. **`to_string()` writes a large or tiny `Float` in full** (`1e300` as 301 digits, `number_text.rs:19`), because Rust's `Display` never uses an exponent, while JSON writes `1e300`. A page and a prompt then show the same number differently.
8. **The book still describes the retired Python target**: `docs/book/05-types.md:139` and `:141` say "generated Python" follows the arithmetic rules, and `corvid build`'s error for an unknown target still lists `python` as the default (`crates/corvid-cli/src/build_cmd.rs:175`), while `--target=python` is refused as retired (`build_cmd.rs:54`).

## The owner's decisions

1. **Approve the change of meaning?** Recommended: yes, for 0.2.7, before the launch.
2. **Ship without a warning-only release first?** Recommended: yes, with the compile-time warning on constant cases in the same release, since the compiler cannot see the run-time values nearly every affected program divides by.
3. **Leave a result that rounds to zero alone?** Recommended: yes; it is rounding, not a value that is not a number.
4. **A local model's non-finite tensor output: an unusable reply (retryable), or a stop?** Recommended: an unusable reply, as a reranker's already is.
