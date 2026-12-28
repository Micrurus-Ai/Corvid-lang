# A built server refuses a route runner built for something else

Readiness 740, found while building 633.

## The question

Since 633, a built server's parent decides which test switches it honours from its own build mark, and each route runner it starts decides from its own. 740 asked what holds the two to agree, and proposed passing the parent's mark to each runner, with a runner refusing a mark unlike its own.

## What was found

They are already held. The parent refuses to start unless the runner beside it has the SHA-256 it was built with (`check_handlers` in the server's source, `server_render.rs`). A build for tests puts the mark in the runner's code, so a runner from a build for tests and one from a plain build are different files with different checksums: either one beside the other kind of server is refused before the server listens, with "the handlers at ... are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`".

A second check of the mark would hold nothing the checksum does not, and two checks of one fact are the kind of copy that drifts. So no code changed; a test holds the guarantee.

## Found on the way

The checksum is compared once, at start. Each request then starts the file at that path again, so a runner replaced while the server runs is run unchecked. Filed as 752 and fixed in the same pull request (`2026-12-28-a-built-server-runs-only-the-runner-it-checked.md`).

## Tested

- `a_server_refuses_a_route_runner_built_for_something_else` (new, in `a_program_and_its_server_build_side_by_side.rs`): a runner from a build for tests beside a plain server, and a plain runner beside a server built for tests, are each refused at start. The file's two other tests pass with it, the second now sharing the new helper.

Not tested: Windows (CI runs it).
