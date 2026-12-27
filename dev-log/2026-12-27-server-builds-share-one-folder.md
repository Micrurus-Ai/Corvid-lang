# Server builds share one folder

`corvid build --target server` writes a small Rust program and compiles it with cargo, inside the project. Every test that builds a server does it in a new temporary project, so every one compiled axum, tokio, tower-http and the rest again. 82 test files in `crates/corvid-cli/tests` build a server; the `workspace tests (cli)` job that runs them took 91 to 165 minutes in six runs of 2026-12-27 and is the longest job of every pull request. Proposal: [a server build reuses its dependencies](../docs/proposals/a-server-build-reuses-its-dependencies.md).

## What changed

- **`CORVID_SERVER_BUILD_CACHE`** (`crates/corvid-driver/src/build/shared_server_build.rs`, new). When it names a folder, the server build passes it to cargo as `--target-dir`, so every build that names the folder reuses the libraries the first one compiled. A relative value is taken from where the command ran. Unset or empty, the build runs the command it ran before.
- **The folder holds the libraries and nothing that grows.** Once the server is copied to its project, the build runs `cargo clean --release --package <its package>` on the shared folder, so what was compiled for that program is removed. If that fails the build still succeeds, with a warning that names the folder.
- **Which folder may be named.** Cargo marks a folder it makes as a build folder (`CACHEDIR.TAG`) and removes files only from a folder so marked. So a missing or empty folder is left for cargo to make; a folder holding other files is refused, and so is one that cannot be written to, before any build work starts, each by name with what to do.
- **`build/mod.rs`** gains five lines: the module; the folder checked at the start of `build_server_to_disk_with`; its arguments on the cargo command; and the removal after the copy.
- **The tests' helper** (`serve_support::built_server`) names a folder when the variable is not set: `generated-servers` inside Cargo's build directory, found through `corvid-test-paths`. 64 test files build through it.
- **CI** sets the variable for every test in the four test shards, to a folder under the runner's temporary directory, so the 18 files that build a server their own way are covered too. The `cli` and `built-programs` shards restore the compiled libraries from a cache; the `cli` shard saves it from `main`, after removing the servers the tests built. Key: operating system, Rust toolchain, ISO week.
- **Documentation**: the CLI reference, the book's building chapter and `CONTRIBUTING.md`.

## Decisions

- **A variable of Corvid's own, not `CARGO_TARGET_DIR`.** Cargo honors `CARGO_TARGET_DIR` already, but it moves every cargo build in the shell, and inside the tests it is the workspace's own build folder, which `corvid-test-paths` reads the tests' binaries, the runtime archive and the Python plugin from. A server build there compiles release artifacts into the workspace's `release` folder. That was happening on the build machine, where `CARGO_TARGET_DIR` is always set: its `release` folder held 7.0 GB of generated servers, about 1,350 of them at 5 MB each, which were removed for this work. It is also why the build removes each program's own compile from a shared folder. The shared folder is a build folder of its own.
- **Opt-in for developers in this slice.** The default for everyone needs an answer for builds that run side by side, and a fallback when the cache folder cannot be written; each is a design choice of its own. It is slice 2 on the backend and AI roadmap.
- **No lockfile in this slice.** The generated program has no `Cargo.lock`, so the libraries' versions are chosen on the day of a project's first build. Shipping one touches how the manifest is rendered (the package's name is in the lockfile, and a `live` program has more libraries), who refreshes it, and which Rust it needs. It is on the roadmap as its own item, and it is why the CI cache's key carries the week.
- **Removing a program's compile, not keeping it.** Kept, a second build of an unchanged program could reuse it, but it does not today in any folder: `corvid build` writes the generated program on every build and cargo compiles it again. So removing it costs nothing now, and it is the difference between a folder that stays near 220 MB and one that grows by 5.7 MB a build. `cargo clean --package` does it and not a hand-written list of file names, so cargo's layout is known in one place, cargo's.
- **Not `.cargo/config.toml`.** An `[env]` entry would cover every test with one line, but its value is a path relative to the checkout, and a machine that keeps its build directory elsewhere would compile servers inside the checkout.
- **The 18 files that build a server without the helper were not edited.** CI covers them through the variable; locally they compile the libraries each time unless the variable is set, which `CONTRIBUTING.md` says. They move to the helper as they are next changed.

## Why it is safe

- Each generated program's package is named for the folder it is written to (`server_package_name`, already there), so two programs with one file name are compiled apart in the shared folder. Held by `two_programs_with_one_file_name_built_at_once_get_their_own_servers`, which builds two `main.cor` at once and checks each server answers its own text.
- Cargo locks the folder while it builds. Builds take turns and wait on nothing else.
- The tests still read the runtime archive and the Python plugin from the workspace's build folder: the variable does not change `CARGO_TARGET_DIR`, which is what `corvid-test-paths` reads.

## Measured

Build machine: 4 cores, Ubuntu under WSL 2 on Windows Server 2022, Rust 1.98.1, 2026-12-27. Test binaries compiled first and run directly, `CARGO_TARGET_DIR` unset so that "before" compiles inside each temporary project as CI does. Other sessions were building and testing on the machine throughout, so every number carries their load (load average 2.3 to 4 during these runs).

| What ran | Runs | Before | After |
| --- | --- | --- | --- |
| One test that builds one server (`a_built_server_serves_its_openapi_document`), shared folder empty | 1 | | 87.5 s |
| The same test, shared folder filled | 2 | 93.2 s, 80.8 s | 24.5 s, 24.1 s |
| Ten test binaries back to back (11 tests, 13 server builds), shared folder filled | 1 | 1,193.5 s | 357.2 s |

- In the group, seven of the eight binaries that build one server took 23.4 to 27.1 s (81.6 to 142.2 s before). The eighth, `an_error_case_is_answered_with_its_status`, took 83.4 s once, 35.4 s and 27.4 s in two later runs; the long one is taken as another session's load.
- The binary with two servers took 41.1 s (155.0 s before) and the one with three took 59.6 s (234.0 s before). Their builds now take turns on the folder and still finish sooner than when each compiled every library at once on four cores.
- Two more runs of the group (one from an empty folder, one repeat) were cut short: another session cleared test binaries from the shared build directory part-way through each. No totals are given for them.
- The libraries alone are 216 MB on disk and 69 MB compressed with zstd, which is what CI caches.
- These numbers were taken before the build removed each program's own compile from the shared folder. That removal is one `cargo clean --package` per build; what a build takes with it is in "Tested" below, and is the same within the noise.
- CI before: `workspace tests (cli)` took 91, 126, 130, 148, 162 and 165 minutes in runs 52049272829, 52056235003, 52046775209, 52055832103, 52048074468 and 52048408966. The run on this pull request is the after.


### In CI

Runs 52110169012 and 52121129370, the first two pushes of this pull request, each with the shared folder empty at the start (no cache exists until `main` saves one), against run 52055832103 on `main` the same day.

| | Before (`main`) | After, first run | After, second run |
| --- | --- | --- | --- |
| `workspace tests (built-programs)`, whole job | 27 min 42 s | 10 min 15 s | 12 min 47 s |
| its `cargo test` step | 23 min 53 s | 7 min 43 s | 8 min 27 s |
| `workspace tests (cli)`, whole job | 148 min 5 s | 87 min 16 s | 70 min 30 s |
| time inside its test binaries, added up | 140.3 min | 81.1 min | 64.9 min |
| of that, the binaries that build a server | 117.8 min (80 binaries) | 47.5 min (82 binaries) | 36.6 min (82 binaries) |

- The `cli` job is still the longest. In the first run, of its 81.1 test-minutes, 33.6 are tests that build no server (one library's unit tests alone are 6.4), and the 47.5 left in server tests are each program's own compile and the tests' own work.
- `workspace tests (rest)` took 55 min 39 s in the first run and 43 min 50 s in the second, against 33 min 46 s to 49 min 11 s in the six earlier ones. It builds no server and restores no cache of this change, so the first is taken as the runner.
- The first run failed on one test: the new `a_second_server_build_compiles_only_its_own_program` reads cargo's lines, and CI sets cargo to print in colour. The test now asks cargo for plain lines. Every other test in the shard passed with the folder shared, and in the second run all of them did.

## Found on the way

- **7.0 GB of generated servers in the build machine's shared build folder**, as above. Removed.
- **The other builds tests start from scratch**, filed on the backend and AI roadmap, read from the code and not timed: `ffi_capsule.rs` compiles the compiler and the runtime a second time into `<target>/host-compliance`; `linked_test_tools_staticlib` runs `cargo build -p corvid-test-tools --release` once per test process, in 53 files, so every shard that links native programs compiles the runtime once more in release mode and then starts cargo in each later test file to find nothing to do; `host_bindings_integration.rs` and `bundle_support.rs` compile a generated Rust host in a folder of their own; `replay_differential.rs` and `replay_mutation.rs` start `cargo build -p corvid-runtime`.
- **What is left of a server test's time is the program's own compile.** With the libraries shared, a test that builds one server still takes about 24 s here. A `corvid build --target server` with the libraries already compiled took 24.2 to 28.1 s in four runs, of which cargo compiling the generated program, optimized, was 14.0 to 15.9 s; the rest is Corvid compiling and linking the handlers. A second build of an unchanged program takes the same again, in a shared folder or the project's own (25.9 s, 14.9 s of it cargo, one run): `corvid build` writes `src/main.rs` and `Cargo.toml` on every build, so cargo sees a changed program every time. Filed on the backend and AI roadmap.

## Tested

All on the build machine, in WSL, each under the build lock.

- `cargo test -p corvid-driver --lib -- shared_server_build package_name_tests`: 6 passed. Five are new, in `shared_server_build.rs`: nothing is shared when the variable is unset or empty; a new folder is left for cargo to make and a relative one is taken from where the command ran; an empty folder is handed to cargo and a build folder is used as it is; a folder holding other files is refused and keeps them; a folder that cannot be written to is refused by name.
- `cargo test -p corvid-cli --test server_builds_share_one_folder`, with the shared folder empty at the start: 2 passed (`a_second_server_build_compiles_only_its_own_program`, `two_programs_with_one_file_name_built_at_once_get_their_own_servers`). The first reads cargo's own lines and holds that the second build compiles one package; the second builds two `main.cor` at once, holds that nothing of either is left in the shared folder, and starts both servers to check each answers its own text.
- With the same shared folder, in the same run: `a_built_server_keeps_python_warm` 2 passed (the built servers found the runtime archive and loaded the Python plugin from the workspace's build folder), `a_built_server_serves_its_openapi_document` 1 passed, `a_built_server_says_where_model_answers_come_from` 3 passed, `a_built_server_starts_as_corvid_serve_does` 2 passed, `a_built_server_compiles_without_warnings` 1 passed. That last one failed once on the way, usefully: before cargo was left to make the folder, `cargo clean` refused an unmarked folder and the build's warning about it is what the test caught.
- After those six test files the shared folder held `CACHEDIR.TAG`, 221 MB, and no entry of any generated program.
- Without the variable, `a_built_server_opens_no_cross_origin_access` (through `built_server`): 1 passed, and `generated-servers` in Cargo's build directory held `CACHEDIR.TAG`, 221 MB and no entry of a generated program.
- With the removal in place, `corvid build --target server` with the libraries compiled took 24.4 s and 25.3 s (two runs; 24.2 to 28.1 s in four runs before it), and `cargo clean --package` on a package with nothing to remove took 0.08 s (one run). A third run took 79.7 s with the same 13.6 s of cargo in it; the rest was not explained and is taken as load.
- By hand: `CORVID_SERVER_BUILD_CACHE=mine` with `mine/letter.txt` in it is refused ("holds files that are not a server build's. Name a new or empty folder..."), exit 2, and the letter is kept.
- `python3 scripts/test_merge_queue_checks.py`: 5 passed; `ci.yml` parses.
- Before any of it, the ten test binaries of the measurement above passed before and after the change.

## Not tested

- **The last change, locally.** After the local runs above, three things changed: the shared folder is checked at the start of the build and not just before cargo runs; a third test was added, `a_folder_holding_other_files_is_refused_before_anything_is_built`; and the test that reads cargo's lines asks for them without colour. The same refusal was seen by hand before the check moved, and the unit tests of the folder rule ran. A local run of the three was spoiled: another session cleared files from the shared build directory while it compiled, and every build in it failed at once. CI ran them: in run 52121129370 `cargo check --workspace --all-targets` passed and `server_builds_share_one_folder` passed, 3 of 3, with the rest of the `cli` and `built-programs` shards.
- **The cache from run to run.** It is saved only from `main`, so the restore finds nothing until this is merged and `main` has run once. What CI has shown is the shared folder within one run, starting empty.
- **Windows and macOS, and the long checks.** The folder is passed to cargo as a path and nothing else is platform-specific, but no test ran there: the first two CI runs were of a draft, which skips the `platform parity` jobs and the other long checks. They run on the push that carries this entry.
- **The whole `cli` shard locally.** CI is the measurement.
- **A cargo too old to mark its build folder** (before `CACHEDIR.TAG`, 2019) would be refused on its second build, since the folder would hold files and no mark. Not tried; the libraries the generated program uses need a newer Rust than that.
