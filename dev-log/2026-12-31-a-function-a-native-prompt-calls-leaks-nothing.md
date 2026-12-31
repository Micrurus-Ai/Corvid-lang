# A function a native prompt calls leaks nothing

Readiness item 812, found while documenting `prompt_functions_native.rs` for item 30.

## What was wrong

When a native prompt's model calls one of its functions, the adapter the compiler writes calls the function and hands the runtime a new string: the result as the model reads it. The runtime read that string with `read_corvid_string`, which copies the text and, by the tool-call rule it was written for, leaves the reference alone. So the string was never let go: one string per call, for the life of the program. A long conversation in a server's handler grew without bound.

## What changed

`RunsBlocking::run` copies the answer's text and then releases the string (`release_string`). The adapter's own doc already said the result is the caller's; the runtime now does what it says.

The same commit gives every `unsafe` block in the file a safety note and denies an undocumented one, and writes down on `NativeFunctions` what reading an argument and running a function rely on: the compiler's table stays alive for the prompt's call.

## Tested

- New `a_function_a_native_prompt_calls_leaks_nothing`: a built program whose model calls two functions twice each, run with `CORVID_DEBUG_ALLOC=1`, counts as many releases as allocations. Before the fix: 15 allocations, 11 releases, one string for each of the four calls.
- `a_durable_function_calling_prompt_resumes_on_either_engine` (6 passed) and `a_function_calling_prompts_retry_resumes_from_the_job_journal` (2 passed).
- `cargo test -p corvid-runtime --lib`: 1364 passed. `cargo clippy -p corvid-runtime --lib`: no undocumented block in the file; the only errors are item 802's two, which main has too.

## Not tested

- Windows and Linux builds; CI runs them.
