# A built server answers an action's returned error with its status

The native half of "an action that fails says so in its status"
([proposal](../docs/proposals/an-action-that-fails-says-so-in-its-status.md)).
`corvid serve` answers an action that returns `Err(...)` with 422, or 409
when the error is a conflict; a built server answered 200. The two tests
that run one program on both servers failed on that difference, as they
are there to.

**What changed.**

- The code generator reads each action's status with
  `corvid_runtime::action_status::of_returned_error`, the function
  `corvid serve` calls, from the program as checked. It is read before the
  native passes run, because they turn a compiler-known type into a
  record: a `Conflict` read afterwards would no longer be one, and would
  be answered 422.
- `corvid_action_answered` takes that status where it took a yes or no
  (0 when the action cannot return an error). The runner's line on
  standard error is now `corvid-returned-error: 422`.
- The generated server reads the status from the line and answers with it
  in place of 200. The body is unchanged. The run that writes a browser's
  page is handed the same status, so the shared
  `browser_answers::action_form` sees what `corvid serve`'s sees.

**Decision: the status travels, not the type.** The server could have
been given each action's status in its route table at build time. It is
the runner that knows whether this answer is an `Err`, and it already
says so on one line; carrying the status on that line keeps one place
that decides and adds no second table to keep in step.

**Tested.** `cargo test -p corvid-cli --test native_routes`: 18 passed.
Three cases there now expect 422 from both servers and compare the
bodies: a JSON call, a browser's form (the page that says the action
returned an error) and a script's form. `cargo check --workspace
--all-targets` is clean.

**Not tested.** 409 from a built server: native code refuses a program
that names a `Conflict` until conflict values in native code (#770) is on
`main`. The case is added to the same test after that. Nothing else of
the workspace's tests was run locally for this half.
