# `Float` arithmetic stops on NaN or an infinity

Status: approved by the owner in writing on 2026-12-23, for 0.2.7 before the January launch, and built in the pull request that carries this page, on both engines. It changes what a correct program computes, so under [What may change](../stability.md) it needed that approval. The owner's answers are under [The owner's decisions](#the-owners-decisions-2026-12-23). Slice 0 (native `%`) shipped first, on its own (#1234).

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
| `a + b`, `a - b`, `a * b`, `a / b` | the answer is past the largest `Float` | ``Float overflow: `1.0e308 * 10.0` does not fit in a Float (the largest is 1.7976931348623157e308)`` |
| `a / b` | `b` is zero (`0.0 / 0.0` included) | ``division by zero: `1.0 / 0.0` `` |
| `a % b` | `b` is zero | ``modulo by zero: `5.5 % 0.0` `` |
| `a.pow(b)` | `a` is negative and `b` is not a whole number | ``pow() of a negative number to a fractional power has no real answer: `(-1.0).pow(0.5)` `` |
| `a.pow(b)` | `a` is zero and `b` is negative | ``pow() of zero to a negative power is division by zero: `0.0.pow(-1.0)` `` |
| `a.pow(b)` | the answer is past the largest `Float` | ``pow() overflows: `10.0.pow(400.0)` does not fit in a Float`` |

- **The first words are `Int`'s.** "division by zero" and "modulo by zero" are the words an `Int` stops with (`IntArithFault::describe`, `crates/corvid-ast/src/int_arith.rs:22`), and "pow() overflows: ... does not fit" is `Int.pow`'s (`number_methods.rs:30`). A program, a person and a test that know one know the other.
- **The values are written in their shortest form that reads back as the same number, with a point or an exponent** (`corvid_ast::float_arith::float_text`, the writer `to_string()` uses too): `1.0e308`, `10.0`, `0.1`. Written out, `1e308` would be 309 digits. A negative value after an operator or before a method is in parentheses (`3.0 / (-0.0)`, `(-1.0).pow(0.5)`). An `Int` operand promoted to `Float` (`10 * 1e308`) is shown as the `Float` it became (`10.0`).
- **Negative numbers are not affected.** A negative operand, a negative answer and `-0.0` are ordinary finite values, computed exactly as before: `-7.5 * 2.0` is `-15.0`, `-7.5 % 2.0` is `-1.5`, `(-2.5).pow(3.0)` is `-15.625`. What stops is an answer past the `Float` range on either side (`-1e308 - 1e308` overflows as `1e308 + 1e308` does), a zero divisor, and a negative number raised to a fractional power, which has no real answer.
- **A host that passes a NaN or an infinity into a built library** (a C caller can) is told ``a Float that is not a finite number: `NaN + 1.0` `` at the first operation that uses it. A program cannot make one.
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

**A tree of `Float` arithmetic whose leaves are only literals and locals** (`total * 0.5 + 1.25`) is tested once, at its root. Each operation adds `a - a` to a running value, which is `0.0` while every answer is finite and NaN as soon as one is not, so one compare and one branch test the whole tree. The test catches an infinity that a later operation turns finite (`1.0 / (1.0 / 0.0)`), because the value is taken where the infinity is made. Only when the test fails does a cold path pass the tree's leaves, with the tree written as a short program, to `corvid_float_tree_failed`. That function works the tree out again with the interpreter's arithmetic and stops, naming the first operation that failed in the order they ran, and its values. So nothing the hot path computed is kept alive for the cold path. **Any other `Float` operation** (one with a call or a list read among its operands, or a compound assignment) is tested where it is made: `fabs(result) < +inf`, and on failure a cold call to `corvid_float_arith_failed(op, left, right, line, held)`. Every one of these failing calls is set up only on the cold path and ends with a trap, so no value is live across it. The run stops with `corvid: runtime error: <sentence>, at line N`, as an overflowing `Int` does. `pow` calls `corvid_float_pow(base, exponent, line)`, which stops as `sqrt` does.

In a library (a `cdylib` or `staticlib`), the failure is held, not a stop, as an `Int` overflow is (`corvid_library_arithmetic_failed`, `outage.rs:278`): the build plan (`outage_plan`) names `Float` arithmetic, a compound assignment on a `Float` and `Float.pow` as operations that can fail, and the test the plan places after the statement unwinds before the result is used.

**Native `%` changed first (slice 0).** Cranelift has no `frem`, so native code computed `a - trunc(a / b) * b`, while the interpreter used Rust's `%`, which is exact. They disagreed on finite numbers: `1e17 % 3.0` was `1.0` on the interpreter and `0.0` in native code, `-0.0 % 1.0` lost its sign, and `1e308 % 1e-10` overflowed in the division. Native `%` now calls `corvid_float_rem`, Rust's `%`, held to the interpreter's by a both-engine test.

**Cost.** The first version tested after each operation, with a failing call that could return. Measured on 2026-12-23, it made a loop of 50 million multiply-adds 38% slower and one with five operations per iteration 43% slower. The returning call kept values alive across it, which added register moves to the chain each iteration waits for. The owner asked for it to be made cheaper before merging, which gave the design above. Measured the same way on 2026-12-24 (an Intel Xeon Silver 4208 at 2.1 GHz under WSL, other builds running, 5 runs with the versions taking turns), the two-operation loop is within the noise (−11% wall time; +4% CPU time over 11 runs) and the five-operation loop is +4% wall time and +9% CPU time. A loop that does nothing but `Float` arithmetic is where this costs most. The full tables are in the [dev-log](../../dev-log/2026-12-23-float-arithmetic-stops-on-nan-or-infinity.md). Skipping the test where an operation is provably finite was not built. Cranelift does not vectorize, so the test blocks no vectorization native code does today.

The browser build (`corvid build --target=wasm`, a preview) emits `F64Add` and friends the same way (`crates/corvid-codegen-wasm/src/lib.rs:1501`); it gets the same test after each operation, calling the page's existing trap path, in slice 3.

## Tensors, embeddings and model numbers

The rule is "a `Float` a program holds is finite", so every place a `Float` reaches a program from a number the runtime made is held to it too:

| Where | Today | Proposed |
| --- | --- | --- |
| `Table.nearest` cosine similarity (`crates/corvid-runtime/src/tables/nearest.rs:10`) | refuses a zero vector by name; the score is finite | unchanged |
| The RAG index's cosine similarity (`crates/corvid-runtime/src/rag/index.rs:326`) | its own second copy, which scores a zero vector and vectors of different lengths as `0.0` silently | calls `tables::cosine_similarity`, the one function, and refuses as it does ([Single source of truth](../../AGENTS.md#single-source-of-truth)) |
| `Tensor.float32(values, shape)` (`crates/corvid-models/src/tensor.rs:61`) | narrows each `Float` with `as f32`, so `1e39` becomes an infinity | refuses a value past the largest `Float32` by name, as `Tensor.int32` already refuses an `Int` past `Int32` |
| A local ONNX model's tensor output (`crates/corvid-models/src/onnx_runtime.rs:151`) | copied as it is, NaN and infinities included, and `to_list()` hands them to the program | a non-finite element is an unusable reply (`RuntimeError::LocalModelUnusable`, an outage of kind `Unusable`), so `try` can retry or catch it. Built in `Runtime::call_model`, which both engines call. A reranker's non-finite score was already refused (`crates/corvid-models/src/reranker.rs:132`), but as a failure `try` cannot catch; it is left as it is |
| A model's typed answer, an embedding from a provider, `random_float()`, `Decimal.to_float()`, `confidence()` | finite: JSON has no NaN, the embedder refuses non-finite vectors (`crates/corvid-runtime/src/rag.rs:34`) | unchanged |

A NaN that is legitimate inside a model (a log-probability of minus infinity, a masked score) stays inside the model's own computation; what is refused is handing it to the program as a `Float`.

## Replay and budgets

- **Replay** re-runs a program's arithmetic, so it follows the rule of the release replaying. A trace recorded before this change, from a run that made a NaN and went on, now stops at the line that made it, and replay reports the divergence there. That is the honest answer: the recorded run computed a value Corvid no longer gives. Traces themselves are unchanged and still read: JSON never held a NaN (it was written `null`).
- **`@deterministic` and replay stay deterministic**: the check is a pure function of the operands.
- **Budgets.** A cost the runtime computes is checked finite already (`crates/corvid-runtime/src/models.rs:780`). A budget a program computes can no longer be NaN, which matters because a NaN limit passes every `spent > limit` test as false. See also the job-loop spend limit under [Found while writing this](#found-while-writing-this).

## Stability

Under [What may change](../stability.md), this is a **change of meaning**, the rarest kind: a program that computes `1.0 / 0.0` or `10.0.pow(400.0)` today gets an infinity, and the book promises it (`docs/book/05-types.md:141`); after this change the run stops. So:

- **The owner approved it in writing** on 2026-12-23, for 0.2.7.
- **Run against this repository's programs.** A search on 2026-12-23 (`git grep` for a literal `/ 0.0`, `% 0.0` and `.pow(` in every `.cor` file of the examples, the recipes, the corpus and the book) found none, and the corpus check (`corvid verify --corpus tests/corpus`) is run with the change. The tests that changed: `parity/float.rs` (division by zero was an infinity; the `inf` in `scalars_to_string_alike`), `parity/entry.rs` (an entry that returned NaN), `parity/number_methods.rs` (`10.0.pow(400.0)` written as `inf`), `parity/decimal.rs` and `corvid-vm`'s `tests/decimal.rs` (a NaN made for `to_decimal`, which the division now stops first), `builtin_methods_e2e.rs` (a NaN made for `to_int_truncated`) and `constant_arithmetic.rs` (which said a `Float` never traps).
- **A warning, in the same release, where the compiler can see the code** (the owner's answer 2: no warning-only release first). The compiler sees only arithmetic written entirely as constants (`1.0 / 0.0`, `1e308 * 10.0`) and a divisor written as zero (`total / 0.0`); the checker folds them with `checked_float_arith` (`crates/corvid-types/src/checker/constant_float.rs`) and warns with `W0215`. A constant expression that calls a calc and reaches such an operation, evaluated while compiling, gets the same warning, where an older arithmetic fault there is the error `E0269`. A warning, not an error, because a program that compiled keeps compiling for the period the stability page gives; the run stops at run time in every case.
- **Release notes**, `docs/releases/next-float-arithmetic-stops-on-nan-or-infinity.md`, under "What changed meaning":

> ### `Float` arithmetic stops instead of making NaN or an infinity
>
> `1.0 / 0.0` was an infinity, `0.0 / 0.0` and `5.5 % 0.0` were NaN, `1e308 * 10.0` and `10.0.pow(400.0)` were infinities, and `(-1.0).pow(0.5)` was NaN. Each now stops the run at its line, on `corvid run`, `corvid serve` and a built program alike, with a sentence naming the operation and its values, such as ``division by zero: `1.0 / 0.0` `` or ``Float overflow: `1.0e308 * 10.0` does not fit in a Float``. Every finite answer is exactly as before. Constant arithmetic that can only stop, such as `1.0 / 0.0`, is also a compile-time warning.
>
> **What to do:** where a divisor can be zero, check it first and say what the answer is then, for example `None` for "no average yet". Where it comes from an action's input, refuse it at the input with `where count > 0`.

## Slices

0. **Native `%` on `Float` computes what the interpreter does**, through one runtime function, with a both-engine test of `1e17 % 3.0`, negative operands, `-0.0` and `1e308 % 1e-10`. A fix, not a change of meaning. Built first, on its own.
1. **The stop, on both engines.** `checked_float_arith` and `FloatArithFault` in `corvid-ast`; the interpreter's `float_arith` and `float_pow` call them; native code tests each result and calls `corvid_float_arith_failed`; a library holds the failure. Both-engine tests (`parity/float_stops.rs`, `parity/number_methods.rs`) run each row of the design table on the interpreter and as a built binary and compare the sentence. Built.
2. **The checker folds constant `Float` arithmetic** with the same function and warns, `W0215`. Built in the same pull request.
3. **An ONNX model's non-finite output is an unusable reply.** Built in the same pull request. Still to come, each on the readiness list: `Tensor.float32` refusing a value past `Float32`, the RAG index calling the one cosine similarity, and the browser build (a preview) testing each operation; until then a browser build computes `Float` arithmetic as IEEE does, which is a narrowing, said on [what works today](../reference/what-works-today.md).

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
6. **A `Float` past the `Int` range is told two ways.** `1e300.floor()` stops on the interpreter with "type mismatch: expected `a Float within Int range for `floor``, got ``1000…0``" (a type mismatch it is not, with the 301-digit number, `expr.rs:442`), and in native code with "expected a finite Float within Int range" (`outage.rs:289`). One sentence, from one place, naming the method and the value. *Done 2026-12-25 for the sentence: one arithmetic error on both engines, `a Float outside the Int range, or not a finite number, cannot become an Int` (`number_methods::FLOAT_TO_INT_FAILURE`). Naming the method and the value is still open: a built program would have to pass both to the runtime.*
7. **`to_string()` writes a large or tiny `Float` in full** (`1e300` as 301 digits, `number_text.rs:19`), because Rust's `Display` never uses an exponent, while JSON writes `1e300`. A page and a prompt then show the same number differently. *Done 2026-12-25: past `1e16` or below `0.0001` a `Float` is written with an exponent and a point (`1.0e300`, `2.5e-7`), on both engines, through `float_text`.*
8. **The book still describes the retired Python target**: `docs/book/05-types.md:139` and `:141` say "generated Python" follows the arithmetic rules, and `corvid build`'s error for an unknown target still lists `python` as the default (`crates/corvid-cli/src/build_cmd.rs:175`), while `--target=python` is refused as retired (`build_cmd.rs:54`).

## The owner's decisions, 2026-12-23

1. **The change of meaning is approved**, for 0.2.7, before the launch.
2. **It ships directly, with warnings**: no warning-only release first; the compiler warns (`W0215`) on the constant arithmetic it can see.
3. **A result that rounds to zero keeps rounding to `0.0`**, like the others.
4. **As proposed**: "no limit" is written as `None`, no `Float` infinity value is added, and a local ONNX model's non-finite output is an unusable reply that can be retried.

The owner also asked whether negative numbers are affected: they are not (see [the design](#the-design)).
