### A test mocks a tool or prompt through a module imported whole (market readiness, item 10a)

**What.** `mock ai.lookup(...)` now replaces the `public` tool or prompt `lookup` of the module imported as `ai`, built as the three slices of [mocking a whole-module import](../docs/proposals/mocking-a-whole-module-import.md).

- Grammar: `mock_decl ::= 'mock' (IDENT '.')? IDENT params ...`, in `grammar.md` with its parse evidence in the drift test. `MockDecl` gains `module: Option<Ident>` and `written_target()`. A third part, `mock a.b.c(...)`, is refused with `E0056` saying what a mock names.
- Resolver: the module part is resolved as the receiver of a call `ai.lookup(...)` is; the member is not resolved as a bare name.
- Checker (`crates/corvid-types/src/checker/decl_eval.rs`): `module_member_mock_target` finds the member with `ModuleResolution::lookup_member`, the lookup a call uses, and refuses as the call does: a first part that is not an import (`E0304`), a member the module keeps private (`E0305`), one it does not have (`E0306`). One function, `imported_member_mock_target`, now serves both spellings: it reads the signature, refuses what is not a tool or prompt with `E0916` saying what it is ("an agent of the module imported as `ai`"), and records the target in `imported_calls` at the member's span, so lowering gives the `IrMock` the declaration's id. The IR is the same for both spellings (the `target_name` kept is the declaration's name).
- Interpreter: no change; `with_mocks` dispatches by id.
- Language server: go-to-definition on `lookup` in `mock ai.lookup` goes to the tool in `ai.cor` (through the resolver binding `ai`); a qualified mock no longer adds a `lookup` of its own file to the symbols or completions.
- Differential verifier: the renderer prints `mock ai.lookup(...)`, and the rewriter's name set includes the alias.
- `E0062` is retired: no error gives it, and the error reference gains a "Retired codes" table, generated from `RETIRED_CODES` in `crates/corvid-driver/src/error_reference.rs`, which `error_reference::explain` (the compiler's tool that explains a code to a coding assistant) also reads. A test holds that no live code reuses a retired one.
- The `E0916` help now gives both spellings: "names it the way a call does".

**Decisions.**
- An unknown first part (`mock search.lookup` with no `search` import) is the resolver's undefined-name error, as for a call `search.lookup(...)`; the checker adds nothing. A first part that is a name of the file but not an import is `E0304`, as for a qualified type.
- The refusal span for `E0916` on a qualified mock covers `ai.describe`.
- Retired codes get their own table on the generated page, kept apart from the live codes so the counts of codes with help do not count them.

**Tested.** All in WSL with cargo-nextest, all passing:
- `corvid-syntax`, every test: 308 (the grammar drift test and the four new parser tests among them, including `mock ai.tools.lookup(...)` refused).
- Library tests: `corvid-resolve` 44, `corvid-types` 636 (eight new checker cases in `tests/mock_targets.rs`: the accepted case, the recorded target, an agent `E0916`, a private member `E0305`, a missing member `E0306`, an alias that names no import, a first part that is not an import `E0304`, the signature), `corvid-ir` 50, `corvid-vm` 333, `corvid-lsp` 37 (new: go-to-definition from `mock ai.lookup`).
- `corvid-types --test source_bypass_corpus` with `corvid-differential-verify --test rewrite_ast`: 24 (new: the qualified mock round-trips through the AST printer).
- `corvid-driver` library plus `what_a_mock_can_replace`, `test_approvals`, `modules_across_files`, `book_snippets_compile`, `builtin_methods_e2e`: 344. `what_a_mock_can_replace` now runs the whole-module mock, an agent through a module refused, the `use` way, two modules' `lookup` side by side answering from the test and from inside each module, and the same result for both spellings.
- `corvid-cli --test fmt --test test_only_some_by_name --test mock_imported --test test_never_waits_for_approval`: 10 (new: `corvid fmt` keeps `mock ai.lookup(...)` as written and the file's tests pass), and `messages_name_no_internal_tasks`: 5.
- The error reference regenerated with `CORVID_UPDATE_SNAPSHOTS=1`; `error_reference` tests 6, including the new `no_code_in_use_is_a_retired_one`.
- `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes.

**Seen failing first.** The new syntax cannot run on `main`: there, the same source `mock ai.lookup(...)` that `a_mock_through_a_whole_module_runs` now runs was refused with `E0062`, which `main`'s own copy of that test and of `crates/corvid-syntax/tests/a_mock_through_a_module_import.rs` asserted. The new tests were not run against `main` themselves.

**Not tested.** The whole workspace's tests (not run, by rule; CI runs them). Native-code tests (not run locally; this feature has no native half). `corvid-cli --test offline_ai`, which also mocks, was left out because it builds native programs. The language server was tested through its functions, not in an editor.

**Interpreter and native.** Tests and mocks run on the interpreter through `corvid test`; a built program carries no tests and no mocks, so this feature has no native half, as no test feature does. The grammar reference, what works today and the book say so.
