# Ending the process while a thread panics does not abort it

Found in review of the hold that keeps other threads quiet as a native program ends. `end_process` changes the panic hook so threads that fail as the runtime goes say nothing. Rust refuses to change the hook on a thread that is panicking, and that refusal is a second panic, which aborts the process with a signal before the end's own status. An end reached while its thread unwinds, from a value dropped by a panic, would have done that.

## What changed

The hook is changed only when the thread is not panicking (`quiet_other_threads_panics`). An end reached while unwinding keeps the hook the process has, and ends with the status it was asked for.

## Tested

On macOS: a new test runs a copy of the runtime's test binary that ends the process from a value dropped by a panic. Without the change the copy aborts with a signal; with it, it ends with the status asked for. The other tests of the process's end pass.

## Not tested

Linux and Windows here; CI runs them. No program is known to reach this today.
