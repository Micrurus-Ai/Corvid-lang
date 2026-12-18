# Follow a request through the server

Start at [the route handler](../crates/corvid-cli/src/serve_cmd/run_route.rs). It asks [who may call the route](../crates/corvid-cli/src/serve_cmd/caller.rs) before running the handler. A route that requires sign-in gets its actor from the verified session.

[Request text](../crates/corvid-cli/src/request_text.rs) explains how a path or query value gets its declared type. [Replies](../crates/corvid-cli/src/serve_cmd/reply.rs) shows how the result reaches the caller.
