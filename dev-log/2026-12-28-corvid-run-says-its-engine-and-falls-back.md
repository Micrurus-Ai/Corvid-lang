# `corvid run` says its engine, and runs a program the code generator refuses late

Readiness item 651, found by reading the code and not reproduced until now.

**Reproduced.** `corvid run` checks a program (`native_ability`) and then builds it. A program the check passes and the code generator refuses stopped the run. Found by comparing the code generator's refusals with the check's and running sixteen small programs through `corvid run`; one disagreed:

```corvid
prompt summarize(text: String) -> Grounded<String>:
    """Summarize {text}"""

agent main() -> Int:
    summary = summarize("a long report")
    kept = Some(summary)
    return match kept:
        Some("short") -> 1
        Some(other) -> 2
        None -> 3
```

Before: `error: failed to run `p17.cor`: native codegen failed for `p17`: [243..257] native codegen does not yet support: this pattern requires the interpreter`, exit 2, from a `corvid` built from `main`. The interpreter starts it and then stops at the prompt, which has no grounded input to cite, so the test and the documents use the same match on a prompt that takes its grounding from an effect (`prompt summarize() -> String uses cited`), which the interpreter runs to its answer with the stand-in model. That form was run after the change only, on all three targets; its output before the change was not captured. The same match on a plain `Option<String>`, a `Result<String, String>`, an `Option<Int>` and an `Option<Option<Int>>` builds; only the grounded one disagrees. The eight programs `scripts/both_engines.py` lists as refused natively are all refused by the check, in its words, so none of them shows this.

**What changed.**

- `run.rs`: plain `corvid run` runs such a program on the interpreter after one line on stderr; `--target native` refuses with the same sentence and exits 1. The build's error keeps the code generator's own error under its words (`anyhow` context), so the kind of failure is read from the type, not from the text. `run_engine.rs` holds the words.
- `--show-engine` prints the engine before the program starts. The native line is printed after the binary exists, so a run that falls back never says it ran as native code.
- `native_ability.rs`: the scan can list. Each place that returned the first refusal now hands it to one of two helpers, which give it back when the scan stops at the first and keep it when the scan lists. A refused condition no longer hides its block in a listing scan. `corvid check --native` prints the list.
- `what-works-today.md` said `corvid run` runs a program on the interpreter. It picks native code when it can; the sentence now says so.

**Decisions.** In the proposal, `docs/proposals/corvid-run-says-its-engine-and-falls-back.md`: why a fallback and not a better stop, why never for `--target native`, why the engine line is asked for, and why the flags are `--show-engine` and `--native`.

- *A fault while compiling falls back too.* The code generator fails in two ways before a binary exists: it refuses a construct, or it raises while compiling one. Both leave a correct program not running and nothing run, so both fall back with the report line. A failed link does not: that is the machine's.
- *Is the fallback safe for a program with effects?* Read in `run_via_native_tier`: before the build there is only the connector start check, which reads settings and sends nothing, and a refusal there is the run's answer, not an error. The build's failure is the only error that falls back, and it comes before the binary is spawned.
- *The real program stays in the test.* The CLI test runs the program above. When the check or the code generator learns it, the test fails and its comment says to put another disagreement there. The words are held without a program by `run_engine`'s own tests.
- *Code generation is not changed.* It is the native session's. The disagreement found is reported, not fixed here: fixing it in the check alone would add a second copy of a rule the code generator owns.

**Found and reported, not filed here** (the list is edited by one session at a time):

- The check passes a text or number pattern inside `Some(...)` on an `Option<Grounded<T>>`, and the code generator refuses it ("this pattern requires the interpreter"). The check should ask the code generator's own rule.
- The check lists the first use only of a grounded number, a grounded `Option` and a retyped local, because the code generator's functions answer with one.
- A `corvid` run from a source tree with no `cargo` on `PATH` fails a native run with "linker error: spawn `cargo build -p corvid-native-runtime`" and does not fall back to the interpreter, unlike a missing C compiler.
- The code generator's "this pattern requires the interpreter" and "this match requires the interpreter" do not say which pattern or why.

**Proof.** See the pull request for what ran and what did not.
