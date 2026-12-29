# The runtime does its work on a stack of its own

## What is wrong

A built program waits for the runtime's work (a table write, a model call, a tool) on the thread that called it, and that work runs on the caller's stack. So how much stack the work gets depends on who started the program:

- **Linux and macOS:** a built program's main thread has whatever `ulimit -s` gave it, 8 MB by default.
- **Windows:** 1 MB until #1549 asked the link for 8 MB.
- **A built library:** it runs on its host's threads, and a host may give its threads a few hundred kilobytes.

A table write needs more than 1 MB. With less, the system ends the program in the middle of the write, and the program writes nothing. Reproduced on macOS: a built program that adds one row is stopped at `ulimit -s 1024`, and runs at 8192.

## The design

The runtime's work is done on a stack of a stated size, 8 MB, on every system and in every kind of built program. This is `work_stack::on_work_stack` in `corvid-runtime`.

The one place native code waits outside a `parallel:` arm is `ffi_bridge::wait`, and a test already holds that every wait goes through it. That wait now boxes its future and polls it on the work stack. The futures the arm scheduler waits on are polled inside that same outer wait, so they get the work stack too. An arm's own stack is the same size: `ARM_STACK_BYTES` is `WORK_STACK_BYTES`, one number. The runtime's own threads, which run the tasks it starts, are given the same size as well, not tokio's default of 2 MB.

The work stays on the calling thread. The thread switches to the work stack with `corosensei::on_stack`, from the library the arm scheduler already uses. Each thread keeps its work stack after its first wait, so later waits reserve nothing. The stack is reserved virtual memory with a guard page, so only the pages used are backed, and work that needs more than 8 MB stops the program loudly.

## Alternatives

- **A thread of its own for the work.** Every wait would hand its future to another thread. The futures borrow from the caller's frames and are not `Send`, so each would have to be rebuilt to be sent, and every call would cost a thread hop. Switching stacks needs neither.
- **Ask every link for a larger main stack.** #1549 did this for Windows, and it is kept. But it does nothing for a library, whose host owns the threads, or for a program started under a lower `ulimit -s`.
- **Grow the stack on demand (`stacker`).** That would add a second stack-switching library beside the one the arm scheduler uses, and it would check the remaining stack at chosen points, not at every wait.

## Three tiers

- **Backend:** a server's route runners and job runners are built programs, so the same table write answers on every machine.
- **Interface and AI:** a model call and a tool are waits like any other, so an assistant's call through a built library gets the same stack as a person's request.

## What it does not cover

Two things still run on the caller's own stack: the generated code of the program itself, and the call into the runtime up to the wait. A table write now runs with 256 KB of caller stack, measured on macOS with a debug build; at 128 KB it is still stopped. A deep recursion in the program's own code uses the caller's stack as before. That stack is 8 MB in a built program on every system, and a program the system stops is said to have stopped (#1549).

## Proof

`crates/corvid-cli/tests/the_runtime_works_on_a_stack_of_its_own.rs` runs one program on the interpreter and in native code, and compares the answers:

- as a built program with 256 KB of stack (on Unix; Windows sets the stack in the link);
- as a built library called from a host thread with 256 KB of stack, on every system.

Before the change, the library test's process was ended by a stack overflow.
