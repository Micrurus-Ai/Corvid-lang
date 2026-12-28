# A pattern's name belongs to its arm

Market-readiness items 555 and 557. The decision and its alternatives are in [the proposal](../docs/proposals/a-patterns-name-belongs-to-its-arm.md).

## What was wrong

A name a `match` pattern bound was a name of the whole body. Measured on 2026-12-28 with a `corvid` built from `main` (`c0ae4d458`):

```corvid
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    match r:
        Ok(v) -> v
        Err(v) -> v
    return v + 1
```

`corvid run --target interp` printed `5` and exited 0. `corvid run --target native` exited 1 with "`--target=native` refused: cranelift error: no variable for local `v` — compiler bug (line 6)" (557). With `v = 100` before the `match` and the name read after it, the interpreter printed `5` (555); the built program's answer for that one is the native session's measurement on `main`, the value from before the `match`, and was not rerun here, because the native runtime library in the shared build folder belonged to another commit when the baseline was measured.

Also accepted before, and measured on the interpreter: `Both(n, n) -> n` printed the second part, `2`; a pattern taking the name of a loop variable was refused only where the types differed (`E0271`).

## What changed

- **The resolver** (`crates/corvid-resolve/src/resolver/arm_names.rs`, new, beside the scope stack in `resolver.rs`). Each arm is a scope: opened before its pattern, closed after its result. A pattern's name is always a new local. A pattern that takes a name any open scope has is refused with `E0347`, pointing back at where the name was first bound; the name is still bound for the arm, so the arm is checked as written and the fault is said once. The names of arms that have ended are kept only to word `E0346` when one is read where nothing has the name. A destructuring statement's pattern is not an arm's and binds names of the body as before.
- **The checker.** With no local shared between arms, or between an arm and the body, its rules for such names had nothing left to refuse. Removed: the `match` half of `checker/branch_bindings.rs` (the names an arm hands on, the types the arms gave a name, `E0272`), the walk in `checker/match_coverage.rs` that decided whether a later arm could find a name empty (`E0274`), and the bookkeeping in `checker/value_before_read.rs` that left such reads to it. `E0272` and `E0274` are in the retired codes of `crates/corvid-driver/src/error_reference.rs`; neither was in a release.
- **The interpreter** (`crates/corvid-vm/src/interp.rs`). It bound a pattern's names into the body's one environment and left them. It now ends them when the arm is done or its guard fails, so a function written later does not capture them and the values are released. No checked program can see the difference in an answer.
- **Native code**: nothing changed. Every arm's names are locals of that arm, which is the case it already ran.

## Decisions

- **Refuse in the resolver, not in the checker.** The task named the checker; the rule is about which names exist where, which is what the resolver decides, and putting it there means no second pass re-derives scopes and every tool that resolves a file gets it. `corvid check` reports it like any other error.
- **Refuse a reused name; do not shadow.** Recorded in the proposal: no `let`, and a refusal can be widened.
- **One name twice in one pattern is refused too.** It follows from "a pattern's name is new", and before, the second silently won.
- **A name of a declaration may still be taken by a pattern**, as before. It is not unsound, and it now ends with the arm.
- **The later-arm read built on 2026-12-26 is withdrawn**, with its two error codes and its release record, before a release carried it. Its learnings and dev-log entries stay, with a note.
- **`crates/corvid-codegen-cl/tests/parity/later_arms.rs` is rewritten, not removed.** Its four programs read an earlier arm's name in a later arm and no longer compile. Each now binds the name in the later arm's own pattern and holds the same answer on both engines. This is the only file of the native session's this change touches.

## Found

Reported to the owner's list, not filed here:

- **1301. Native code still carries the way to hand a failed guard's value to later arms** (`lowering/expr/match_value.rs`, the handed-on names in `dataflow/cfg.rs`, and the by-name refusals for a grounded `Option` and for a counted value bound before the `match`). No program reaches it now. Stronger: the native session removes it.
- **1303. A lambda's parameter, the name after `try ... else`, a `replay` arm's capture and a `parallel for` item shadow an outer name without a word**, where a pattern doing the same is now refused. One rule for every name that lives in an expression would be stronger: refuse them all, or decide shadowing for all.
- **1305. `value_before_read.rs` still joins the paths of a `match`'s arms and of `a if c else b`, `and`, `or` and `try`**, with messages for a name only some of them gave a value. An expression can no longer give a name of the body a value, so those messages cannot be reached. Stronger: remove the joins that no statement feeds, with the proof that none does.
- **1307. Native code refuses a function written in a `match` arm and a method call in an arm of a `match` on an `Option`**, by name. Found while writing the both-engines program; both run on the interpreter. Already refusals by name, so nothing misleads; listed so the widening is not lost if it is not already on the list.
- **1309. The diagnostic's first line cuts a message at its first colon.** `E0346`'s reads "`v` is read outside the match arm that binds it" and the rest is under the source line; `E0347`'s has no colon before its end and is printed whole, twice. Not new, and not changed here.

## Tested

All in WSL on 2026-12-28; the counts are from each run's `test result:` line.

- **Seen failing before.** With a `corvid` built from `main`: the 557 program checked, printed `5` on the interpreter and was refused by native code as a compiler bug; the 555 program checked and printed `5` on the interpreter; `Both(n, n) -> n` checked and printed `2`. So every refusal the new tests hold was a program accepted before. The new unit tests do not compile against `main` (the two error kinds do not exist there), so they were not run before the change; the programs in them were.
- `cargo test -p corvid-resolve --lib`: 64 passed, 0 failed. 15 are new, in `resolver/arm_names.rs`: each refusal with its line and the line it points back at, both messages and both helps word for word, and each allowed edge.
- `cargo test -p corvid-types --lib`: 805 passed, 0 failed.
- `cargo test -p corvid-driver --lib`: 378 passed, 0 failed, with the error reference regenerated (`CORVID_UPDATE_SNAPSHOTS=1` on `the_error_reference_matches_the_diagnostic_kinds`, then run again without it).
- `cargo test -p corvid-driver --test a_name_has_a_value_before_it_is_read --test book_snippets_compile`: 4 passed and 7 passed. The book's new blocks are in the second: two `corvid-error` blocks pinned to `E0346` and `E0347`, three that compile.
- `cargo test -p corvid-vm --lib`: 350 passed, 0 failed, 1 ignored.
- `cargo test -p corvid-cli --test a_patterns_name_belongs_to_its_arm_on_both_engines`: 5 passed. Four hold the refusals from `corvid check`, `corvid run --target interp` and `corvid run --target native`, word for word the same; one runs the program of arm-owned names on both engines: `187; 24; 8; 15; 96; 2` from each.
- `cargo test -p corvid-cli --test a_local_keeps_one_type_across_a_branch --test messages_name_no_internal_tasks`: 3 passed and 5 passed.
- `cargo test -p corvid-codegen-cl --test parity later_arms`: 4 passed, 495 filtered out.
- `cargo check --workspace --tests`: exit 0. Its one warning, an unused function in `corvid-driver/src/standard_tools.rs`, is on `main`.
- The count of refused programs in the repository, in the release record: `corvid check` on 288 `.cor` files, 161 Markdown code blocks and 514 programs in Rust test strings.

## Not tested

- The rest of the test suite was not run here: the other 495 native parity tests, the REPL's tests, the other tests of `corvid-cli` and `corvid-driver`, `corvid-lsp`, the playground's checker. They share the resolver, so the pull request carries `full-ci`. A search of every Corvid program written whole as a string in a Rust test found none the rule refuses outside the tests rewritten here; a program a test assembles from pieces would only show in CI.
- The 555 program on a build from `main` was not rerun here (see above).
- Windows and macOS: not run.
