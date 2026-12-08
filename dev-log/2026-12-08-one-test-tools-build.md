### Tests build the test tools once per process

Driver tests failed now and then under a full parallel run. Two recent cases were `a_grounded_value_has_the_same_json_form_on_both_tiers` and `a_loop_leaves_a_stream_early_on_both_tiers`; each passed when run alone.

**Cause:** eleven test files each ran their own `cargo build -p corvid-test-tools`, some once per test. One test then linked the staticlib while another test's build in the same process was rewriting it. `corvid_test_paths::linked_test_tools_staticlib` already builds once per process for exactly this reason, but those files never moved to it.

**Fix:**
- Every copy now calls the helper.
- A new test, `only_the_shared_helper_builds_the_test_tools`, fails when any test file under `crates/*/tests` builds the test tools itself. It found an eleventh copy, in `runtime_stamp.rs`, which the first search had missed because it passes `-q`.
