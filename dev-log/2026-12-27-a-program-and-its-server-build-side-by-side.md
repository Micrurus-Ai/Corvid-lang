# A program and its server build side by side (readiness 663)

**What changed.** `corvid build --target server` now writes the server's route runner as `target/bin/<name>-routes`. A plain `corvid build` keeps writing `target/bin/<name>`. Before, both wrote `target/bin/<name>`, so each build broke the other. The program built first then said "a route runner serves one request…" and exited 1. The server built first would not start, and blamed sign-ins or Python. A job runner already had a name of its own (`<name>-jobs`).

A built server also records the SHA-256 of the route runner it was built with, and checks the file beside it before it starts. If another build replaced it, the server refuses to start: "the handlers at `…` are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`".

**Why this way.** Desktop's three testers each did the two builds a brief asked for, and each lost one of the two. Separate names stop the clash itself. The digest catches any other replacement too, such as an older build's runner copied in, and names the cause instead of failing on whatever the wrong runner does first. Hashing a runner once at start takes milliseconds. Another considered option was separate folders for the program and the server. It was not taken because the program and the runner share what the build places beside them (the Python bundle, the certificate authority, recorded answers), and two folders would mean two copies of each.

**Found by** the AI testers on the nightly of 2026-12-27 (testers 2, 4 and 5).

**Tested.**
- New `a_program_and_its_server_build_side_by_side` (2 tests). The first builds the program, then the server, then the program again, and runs both after each build. The second replaces the runner with the program's binary and checks the server refuses to start and says why. Both failed before the change: the program printed "a route runner serves one request", and the server started with the wrong runner beside it.
- Updated for the new name and still pass: `build_server` 5 (its leak test now swaps in a failing handler after the server starts, since the start check refuses one swapped in before), `built_server_live` 2, `native_routes` 29, `several_approvals_in_one_request` 4, `a_built_server_starts_from_any_directory` 2, `a_built_server_starts_as_corvid_serve_does` 2, the driver's build unit tests 43.

**Not tested.** Windows: the name gets `.exe` the same way as before, but no Windows machine ran it. The whole CLI suite was not run locally. No answer under `corvid serve` changes.
