# Native code refuses a read of a local nothing wrote

## What is wrong

The checker refuses a read of a name that some path leaves without a value (`E0275`), before either engine runs. That check is the only thing in front of a wrong answer in a built program.

Native code generation keeps each local in a Cranelift variable. When Cranelift is asked for a variable on a path where nothing wrote it, it uses zero and says nothing. Its own comment says this "will have no effect since this situation happens in unreachable code". For Corvid that is not so. Before `E0275`, a built program read such a local as `0`, as an empty text or as the empty list, and exited `0`, where the interpreter stopped with "local binding #1 is unbound" (#1404).

So if a gap in the checker ever lets such a read through again (a new statement form, a lowering rewrite the checker never sees, a lifted `match` arm), a built program answers wrong in silence. The interpreter stops, so the engines disagree, and the built program is the one that is wrong.

## The design

Native code refuses to build a function in which some path reads a local before anything writes it. The refusal names the local and the agent, and says it is a fault in Corvid, not in the program, as code generation's other internal faults do. It holds in a release build, not only in a debug build.

The question is the one liveness already answers. A local that is live where a function begins is read on some path before any write. The ownership analysis (`dataflow/cfg.rs`, `dataflow/liveness.rs`) builds a CFG of each agent and computes liveness, but only for reference-counted locals, because ownership is all it serves. The check is:

1. The CFG builder records the reads of every local, not only reference-counted ones, in a second set beside the one ownership reads (`all_reads`). The ownership plan keeps reading the set it reads today, so no `Dup` or `Drop` moves.
2. Liveness runs over the full set once per agent.
3. Any local live into the entry block that is not a parameter (and not a name the compiler binds before the body: a captured value of a lambda, a `for`'s variable, a lifted arm's inputs) is refused as an internal fault naming it.

Two things the ownership CFG records are ownership's own, not the program's, and the full read set leaves them out (found by the native parity suite, which they made refuse six checked programs):

- **The read a rebinding makes of the old value**, to release it. When a name is first bound in both arms of an `if`, lowering takes the second arm's binding as a rebinding of the first, so ownership records a read of a value the run never gave on that path. Releasing it releases nothing; it is not a read the program makes.
- **The exit edge from the head of `while true`.** Ownership places drops on that edge, but a run leaves such a loop only by a `break`. A name first bound in the loop and read after it is written on every path a run can take, and the checker accepts it.

This runs on the IR that native code lowers, after every rewrite, so it judges the program as compiled, not as written. That is the point: it catches what the checker cannot see.

## Why not the alternatives

- **Write zero first, as Cranelift does.** This is the silent wrong answer the item is about.
- **A debug assertion.** The release build is what users run.
- **Run the checker's `E0275` analysis again on the IR.** That analysis reads the written program (the AST). The IR is what lowering produces, so the check that matters for native code is on the IR. The two answer different questions: "can the author's program read an unset name" against "does the compiled program read an unset local". The second needs the CFG native code already builds, so no second CFG is written.
- **Give every local a slot that holds "unset" and test it at every read.** That costs every read in every program, to guard against a compiler fault.

## Single source of truth

The CFG and liveness are the ones ownership uses: one linearisation of the IR, read by two clients. The new check adds no CFG of its own.

## Three tiers

- **Backend:** a built server's route runner and job runner are built programs, so the same guard holds for them.
- **Interface:** nothing changes. A page is drawn from the same values.
- **AI:** an assistant calling an action through a built server gets the interpreter's answer or a loud refusal, never a zero the program did not compute.

## Interpreter and native code

The interpreter already stops on an unbound local, by name. This makes the built program refuse at build time where it would have read zero. A program that the checker passes and both engines run is unchanged, which the native parity suite holds.

## Slices

One slice: the second read set, the check, and tests.

- A unit test hands lowering an IR agent that reads a local on one branch only, which no checked source can produce, and expects the refusal.
- The native parity suite and the driver's native tests run unchanged, so no checked program is refused.

## Out of scope

- The checker's `E0275` itself.
- Reads of a field of a record before the record is built. Those are not locals.
