# `corvid run` says its engine, and runs a program the code generator refuses late

Readiness item 651. `corvid run` checks a program (`native_ability`) and picks an engine. Two things were wrong. It said nothing when it picked native code, so an author could not tell which engine ran. And when the check passed a program the code generator then refused, the run stopped with `native codegen failed`, though the program is correct and the interpreter runs it.

A program that shows it (found 2026-12-27; the stand-in model answers the prompt):

```corvid
effect cited:
    data: grounded

prompt summarize() -> String uses cited:
    "Summarize the report"

agent main() -> Int:
    summary = summarize()
    kept = Some(summary)
    return match kept:
        Some("short") -> 1
        Some(other) -> 2
        None -> 3
```

```console
$ corvid run main.cor
error: failed to run `main.cor`: native codegen failed for `main`: [...] native codegen does not yet support: this pattern requires the interpreter
```

## The three tiers

The backend knows, before anything runs, every statement native code cannot run; an author, and a coding assistant asking the compiler, can now read that as a list (`corvid check --native`) in place of one refusal at a time. The interface gains nothing here: no page is drawn. An assistant gains nothing at run time: which engine runs a program changes no action, effect or approval.

## What is built

**The fallback.** Plain `corvid run`, when the check passed and the code generator fails to compile the program (a construct it refuses, or a fault while compiling), prints one line on stderr and runs the program on the interpreter:

```console
$ corvid run main.cor
↻ running via interpreter: native code could not build this program: this pattern requires the interpreter (line 11). `corvid check --native` did not list this, which is a bug in Corvid and not in your program; please report it at https://github.com/Micrurus-Ai/Corvid-lang/issues
1
```

- It is never silent, and never taken when the author asked for native code: `corvid run --target native` refuses with the same sentence and exits 1 (it used to exit 2 behind `native codegen failed`), and `corvid build` is unchanged.
- It is safe for a program with effects. The code generator fails before a binary exists, so nothing of the program has run; the only step before it reads the connector settings and sends nothing. A binary that was built and then fails is not a fallback: its exit status is the run's.
- A failed link or a file that cannot be written is the machine's, not the program's, and keeps its own handling.

**The engine line.** `corvid run --show-engine` prints one line on stderr before the program starts: `↻ running as native code`, or the `↻ running via interpreter: ...` line. Without the flag a native run says nothing, as before, and stdout is the program's alone either way.

**The list.** `corvid check --native` prints what the check finds, each entry in the words `corvid run` and `corvid build` give, with the agent and line, and exits 0. The list and the check are one scan: `native_ability` stops at the first refusal, and the same scan asked to list keeps each and goes on to the next statement, so the list begins with the check's own answer. A test holds that.

## Alternatives

- *Keep stopping, with a better message.* A correct program still would not run because two parts of the compiler disagree. Refused.
- *Fall back for `--target native` too.* The author declared the engine; running another is a silent change of what was asked. Refused.
- *Say the engine on every run.* `corvid run` prints the program's output and nothing else when all is well; a line on every run is noise in scripts and in the book's transcripts. Refused; the line is asked for.
- *An environment variable, or `--verbose`.* `corvid run` has no verbosity flag, and a general one would promise more than one line. A flag named for what it prints reads plainly: `--show-engine`.
- *`corvid check` always lists.* Most programs are served or run on the interpreter; the list would follow every check of a program with a tool. It is asked for with `--native`, the word `--target native` already uses.
- *Make the check and the code generator share one list.* That is the fix for each disagreement and is the native session's: the code generator's refusals are raised where it lowers each construct, and several are already asked by the check (`supports_match`, `unsupported_grounded_number_use`). This change does not touch code generation. It makes a remaining disagreement cost a line on stderr in place of a stopped run.

## Not in this change

- The list holds what the check finds. A refusal only the code generator raises is not in it, which is the disagreement itself; each one found is a bug to fix in the check.
- A use of a grounded number, a grounded `Option` or a name bound again with another type is listed at its first place only, because the code generator's own lists answer with one.
- The list is made for a plain build: not for `--target=server`, `--with-tools-lib`, this machine, or `corvid.toml`.
- `corvid build` gains no fallback: there is no interpreter in a built program.

## Stability

[What may change](../stability.md), "Meaning" and "Commands and flags": a program that stopped now runs, on the interpreter, with a line on stderr; no correct program's result changes. `corvid run --target native` on such a program exits 1 where it exited 2, as the exit rule in the command reference says a refused program does. Both flags are new. The release record is `docs/releases/next-corvid-run-says-its-engine-and-falls-back.md`.
