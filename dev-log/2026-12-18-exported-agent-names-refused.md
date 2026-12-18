### An exported agent may not take a name the C library or the runtime uses

**The finding.** While building table operations in a library, a `pub extern "c" agent read(...)` was exported as the C symbol `read` and replaced the system's `read()` in the host's process. SQLite and the async runtime then called the agent whenever they read a file, and the library stopped with "Cannot start a runtime from within a runtime", a message that named neither the agent nor the clash. Nothing warned the author.

**Fix.** New error `E0270` (`TypeErrorKind::ExternCNameTaken`), raised by `check_extern_c_signature` (`crates/corvid-types/src/checker/decl_extern_c.rs`). An exported agent is refused, by name, when it is named for:
- a C library function: the 1,130 names in `crates/corvid-types/src/c_library_names.rs`, which are the functions the Rust `libc` crate (0.2.191) binds for Unix and Windows, plus `<math.h>` with its `f` and `l` forms;
- `main`;
- anything starting with `corvid_`, the runtime's own prefix.

An agent that is not exported may still be called `read`.

**Decided.** The checker refuses the name. Exporting every agent under a prefixed symbol was not chosen, because it would change the symbol of every agent already exported and break hosts that link the generated header. A link-time check was not chosen either, because it fails late. The reasoning is in [exported agent names](../docs/proposals/exported-agent-names.md). The prefixed export stays on the backend roadmap as the stronger follow-up, since it covers names other libraries define.

**Stability.** This is a new refusal of a mistake. A program that exported such a name replaced a system function in its host. It belongs under "What stopped compiling" in the next release notes. The one program in the repository that did this was a test library exporting `rename`, now `rename_second` (`crates/corvid-runtime/tests/cdylib_catalog.rs`). No example and no book program is affected.

**Proof.** `crates/corvid-types/src/tests/exported_agent_names.rs` covers `read` with its full message and hint, other C names, `main`, a `corvid_` name, names that are accepted, and an unexported `read`. The test in `c_library_names.rs` holds that the list is sorted and contains the names that clash. The error reference row is generated from the kind.

**Tested.** `cargo test -p corvid-types --lib` (616 passed); `corvid-driver` `error_reference` (3 passed); `corvid-runtime --test cdylib_catalog` (31 passed); `messages_name_no_internal_tasks`; `corvid verify --corpus tests/corpus`, which fails only on the deliberate `should_fail` fixture. **Not tested:** a build on Windows or Linux. The list is checked against names, not against each target's own C library.

**Interpreter and native.** This is a compile-time refusal, the same for `corvid run`, `corvid test` and `corvid build`.
