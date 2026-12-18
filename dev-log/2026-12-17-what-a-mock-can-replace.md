### A mock that cannot replace its target says what a mock can replace (market readiness, item 10a, first half)

**The finding.** A `mock` naming something other than a tool or prompt failed with "cannot call a value of type `mock target describe`": it named neither what was wrong nor what to write. `mock ai.lookup(...)`, through a module imported whole, failed in the parser with "expected `(`".

**Fix.**
- New error `E0916` (`TypeErrorKind::NotAMockTarget`), raised by `check_mock` (`crates/corvid-types/src/checker/decl_eval.rs`). The message names the target and what it is (an agent, a function, a type, a name built into Corvid, a module imported whole), with "imported with `use`" when it came from another file. For an agent it says to mock the tools and prompts the agent calls. The help states the full list a mock can replace, read from the checker: a tool or a prompt, declared in the file or imported by name with `use`.
- A name declared nowhere is no longer reported twice: the resolver's unknown-name error stands alone.
- New parse error `E0062` (`ParseErrorKind::MockOfModuleMember`) for `mock ai.lookup(...)`: not built yet, and what works today (`use lookup` on the import line, then `mock lookup(...)`). This is a better refusal, not a grammar change: the same source is refused as before, and `mock_decl` in `grammar.md` is unchanged.
- The book's testing chapter says what a mock can replace and what to do for a module imported whole.

**Found on the way, fixed.** The word for each kind of declaration was written out twice, in the resolver (`decl_kind_label`) and in package pages (`kind_label`). It is now one method, `DeclKind::label`, which the new message also reads. No change in what either prints.

**Decided.** The whole-module form is proposed, not built: [mocking a whole-module import](../docs/proposals/mocking-a-whole-module-import.md) chooses `mock ai.lookup(...)`, written the way the call is written, over keeping `use` as the only way, `mock lookup from ai`, a `mock ai:` block, or the module's path. Grammar is shared with the interface side, so it waits a working day.

**Proof.** `crates/corvid-types/src/tests/mock_targets.rs` (one case per kind of name: agent, calc, type, built-in, undeclared; tool and prompt still accepted), `crates/corvid-syntax/tests/a_mock_through_a_module_import.rs` (E0062, and the form it gives parses), `crates/corvid-driver/tests/what_a_mock_can_replace.rs` (an imported agent, the whole-module form, and the way the message gives runs and passes). `crates/corvid-cli/tests/mock_imported.rs` now holds the new wording.

**Interpreter and native.** A compile-time message: the same for `corvid test`, `corvid run` and `corvid build`.
