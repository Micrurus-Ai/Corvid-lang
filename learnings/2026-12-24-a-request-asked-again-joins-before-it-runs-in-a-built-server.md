# A request asked again joins before it runs, in a built server

On a server built with `corvid build --target=server`, the same request sent again while its approval waits now joins that approval before its handler runs, as it does under `corvid serve`. The handler does not run, so whatever it would have done before its `approve` is not done a second time: a table write, a model call. The caller is answered `202` with the approval that waits.

Held by `crates/corvid-cli/tests/an_approval_does_what_comes_before_it_once.rs`, which runs on both servers.
