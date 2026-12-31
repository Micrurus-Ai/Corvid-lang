# A host's tool is not replaced when a library's runtime starts

## What it is

A program built as a library that a host loads (`corvid build --target cdylib`) can have its tools supplied by the host through `corvid_register_tool`. A host may register them before its first call. That first call starts the runtime, and starting registered every `#[tool]` linked into the library by `insert`, which replaced a host's tool of the same name. The host's tool then never ran.

On Windows, `cdylib_catalog`'s `a_tool_or_prompt_argument_outside_its_refinement_inside_a_library_returns_a_runtime_error` failed this way (pc's run on 2026-12-31): the host's `echo_string` was never called (`ECHOED` was 0), and the panic poisoned the test file's build lock, so 16 other tests failed after it. A linked `#[tool]` registers on start now only if no tool of that name is registered already, so a host's own registration wins whichever comes first.

## Decisions

- **The host's registration wins.** A host registers a tool to supply or replace it; letting a linked one replace it on start ignores the host's explicit call. A registration after start already replaced the linked one, so the order no longer matters.
- **No refusal for two of the same name.** A host replacing a linked tool is how an embedding supplies its own implementation, and it is what a registration after start already did.

## Tested

On macOS: the new `a_tool_the_host_registered_is_not_replaced_by_a_linked_one`, which failed before the change and passes after; the runtime's lib tests (1319); `cdylib_catalog` (35).

## Not tested

- On Windows, the cause is inferred, not reproduced: the macOS build does not keep the linked `echo_string` in the library, so the test passed there before the change too. pc is asked to run `cdylib_catalog` on Windows with this change.
