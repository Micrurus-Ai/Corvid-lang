# A mock is in the dependency graph

Readiness item 241, issue #1184.

**What was weak.** A `mock` declares no name, so `corvid-resolve`'s dependency graph skipped it: `decl_name` is `None` for a mock, and `build_dep_graph` dropped every declaration without one. No edge led from a test file to the tool or prompt its mock replaces, in either spelling. The question a coding AI asks the compiler, `callers_of` (and `impact_of_change`, which is built on it), did not list the mock either, so a change to `ai.lookup` was not said to touch the test file that replaces it. Two more gaps of the same kind, found while reading the search: a call inside a mock's body or a fixture's body was not found by `callers_of` (it searched agents, actions, calcs, tests, evals and routes only), and a changed mock was not named by `impact_of_change`, since its label came from `decl_name`.

**Design.** A mock is an edge of its own kind, "replaces", not a "uses" edge:

- In `DepGraph`, `mocks: Vec<MockEdge>` holds each mock with what it replaces among the file's names (the tool or prompt for `mock lookup(...)`, whether declared in the file or brought in with `use`; the import alias for `mock ai.lookup(...)`, with the member `lookup`), what its parameters, return type and body use, and its span. `mocks_replacing(id)` and `mocks_using(id)` read it.
- It is kept apart from `forward` and `reverse` because a mock does not call its target, and the REPL's redefinition cascade, which reads those, has no mock to recompile. A mock with a made-up `DefId` in the "uses" edges would have been simpler to add and wrong to read.
- What a mock replaces is read in one place, `corvid_resolve::mock_replaces`, from the binding the resolver already gives the name the mock wrote. `callers_of` calls it for `mock lookup(...)`; for `mock ai.lookup(...)` it matches the alias against the module's imports, as it does for `ai.lookup(...)` calls.
- `callers_of` answers a mock with the new use `mock`, held by `mock lookup` or `mock ai.lookup`, at the name it wrote. Mock and fixture bodies are searched like a test's.
- `impact_of_change` labels a changed mock `mock ai.lookup` and lists the uses of `lookup`, the calls the mock stands in for under test.

**Three tiers.** The backend side is the graph and the search. The interface is not touched. The AI side is the point: an assistant that asks `callers_of` or `impact_of_change` about a tool now hears about the test file that replaces it.

**Tested** (in WSL, on this branch):

- `cargo test -p corvid-resolve --lib`: 47 passed, among them three new depgraph tests, one per spelling: `mock lookup(...)` beside the tool (with the call in its body), `mock ai.lookup(...)` through the alias, and `mock lookup(...)` after `use lookup`.
- `cargo test -p corvid-driver --test callers --test change_impact`: 4 and 6 passed, among them `a_mock_is_found_in_both_spellings_and_its_body_is_searched` (the mock in all three spellings, a call in a mock's body and in a fixture's) and `a_changed_tool_names_the_test_file_that_mocks_it`. With the driver's source changes taken out, both test files fail to compile, since the use `mock` does not exist.
- `cargo test -p corvid-cli --test compiler_mcp`: 8 passed (the tool description changed).
- `cargo check --workspace --tests`: passed.

**Not tested.** No MCP-session test was added for the `mock` use; the MCP tool returns `callers_of`'s answer unchanged, which the driver tests hold. Nothing re-runs tests by the graph yet, so "an incremental check of what to re-run" has the edge to read but no reader.
