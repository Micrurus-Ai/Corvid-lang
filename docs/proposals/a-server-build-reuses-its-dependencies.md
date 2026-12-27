# A server build reuses its dependencies

`corvid build --target server` writes a small Rust program around the compiled handlers and compiles it with cargo. Cargo compiles it inside the project, in `target/server/target`, so the first server build of every project compiles axum, tokio, tower-http and the rest again before it compiles the program's own code, which takes seconds.

Two groups pay for that:

- **Corvid's own tests.** 82 test files in `crates/corvid-cli/tests` build a server, each test in a temporary project of its own, so each build is a first build. The `workspace tests (cli)` job that runs them took 91, 126, 130, 148, 162 and 165 minutes in the six runs of 2026-12-27 read for this proposal (runs 52049272829, 52056235003, 52046775209, 52055832103, 52048074468 and 52048408966), and it is the longest job of every pull request.
- **A developer.** Each new project's first server build takes the full compile.

## Measured before

On 2026-12-27, on the project's build machine (4 cores, Ubuntu under WSL 2 on Windows Server 2022, Rust 1.98.1, builds on ext4), with each test binary already compiled and run directly, `CARGO_TARGET_DIR` unset so cargo compiles each server inside its temporary project as it does in CI. Other sessions were building on the same machine, so each time carries their load; the build lock that serializes workspace builds was held for every run.

| What ran | Runs | Wall time |
| --- | --- | --- |
| One test that builds one server (`a_built_server_serves_its_openapi_document`) | 2 | 93.2 s, 80.8 s |
| Ten test binaries back to back (11 tests, 13 server builds) | 1 | 1,193.5 s (19 min 54 s) |

The ten binaries are the single test above and `a_built_server_opens_no_cross_origin_access`, `a_body_too_large_is_answered_not_cut_off`, `a_bytes_body_arrives_alike_on_both_servers`, `a_built_server_starts_as_corvid_serve_does`, `a_media_answer_is_sent_alike_on_both_servers`, `an_error_case_is_answered_with_its_status`, `a_refused_caller_leaves_the_same_trace_on_both_servers`, `a_refused_entry_names_its_field_alike_on_both_servers` and `a_built_server_says_where_model_answers_come_from`. In the group the one-server tests took 81.6 to 142.2 s each; the binary with three servers, built at once on four cores, took 234.0 s.

## The design

**One variable names a folder that server builds share.** When `CORVID_SERVER_BUILD_CACHE` names a folder, the server build tells cargo to compile there (`--target-dir`), and every build that names the same folder reuses the libraries the first one compiled. The finished server is still copied to the project's `target/server/`, as now. When the variable is not set, nothing changes.

```sh
export CORVID_SERVER_BUILD_CACHE=~/.cache/corvid/server-builds
corvid build src/shop.cor --target=server      # compiles the libraries once
cd ../another-app
corvid build src/main.cor --target=server      # compiles only its own program
```

It is safe to share because each generated program's package is named for the folder it is written to (`server_package_name`, which already existed for this): two programs with one file name have two packages, so cargo compiles them apart in the shared folder, and neither build can copy out the other's server. Cargo holds a lock on the folder while it builds, so two builds at once take turns; nothing waits on anything but cargo's own lock, so there is no order in which they can block each other.

**The shared folder holds the libraries and nothing that grows.** Once a server is copied to its project, the build removes what cargo compiled for that program (`cargo clean --package`, on that one package), so a build leaves the folder as it found it. Without this each project, and each test that builds a server, would leave 5.7 MB behind for good: the build machine had 7.0 GB of them, from about 1,350 server builds its tests had left in a build folder they shared by accident. It costs nothing a build has today: `corvid build` writes the generated program again on every build, so cargo compiles it again on every build, shared folder or not (measured, one run: a second build of an unchanged program in its own folder took 25.9 s, 14.9 s of it cargo compiling the generated program again). If removing fails, the build still succeeds and a warning names the folder.

Cargo makes the folder, and marks a folder it made as a build folder; it removes files only from a folder so marked. So the variable names a new or empty folder, or one an earlier server build made. A folder that holds other files is refused before any build work starts, so nothing a person keeps there is compiled over or removed, and so is one that cannot be written to; each refusal names the folder and says what to do. A relative value is taken from where the command was run.

### Why a variable of Corvid's own, and not `CARGO_TARGET_DIR`

Cargo already honors `CARGO_TARGET_DIR`, and a server build inherits it. But that variable moves every cargo build the same shell runs, and it points a server build into another project's build folder. Inside Corvid's tests that is the workspace's own build folder: the tests read their own binaries, the runtime archive and the Python plugin from it (`corvid-test-paths` resolves it from `CARGO_TARGET_DIR` first), and a test run would then compile servers in release mode into the folder the workspace's release artifacts live in. The shared folder is therefore a build folder of its own, and is never the workspace's.

### Tests and CI

- **CI sets the variable once for the test shards** (`.github/workflows/ci.yml`), to a folder under the runner's temporary directory. Every test inherits it, whichever helper it builds its server with: 18 test files build through their own helper or a direct command, and they are covered without being edited.
- **`serve_support::built_server` names a folder when the variable is not set** (`generated-servers` inside Cargo's build directory, found through `corvid-test-paths`), so the 64 test files that use it are fast on a contributor's machine without any setting. `cargo clean` removes it with everything else. A contributor who wants the same for the other 18 files sets the variable; `CONTRIBUTING.md` says so.
- **The libraries are cached from run to run** for the two shards that build servers (`cli` and `built-programs`), in one cache both restore. The `cli` shard saves it, from `main` only, after removing anything a stopped build left of a server (`corvid_generated_*`), so it holds the libraries and nothing else: 216 MB on disk, 69 MB compressed with zstd, measured on the build machine. Its key is the operating system, the Rust toolchain and the ISO week. The week is there because the generated program has no lockfile (see below): the libraries' versions move, and a cache kept longer would fill with versions no build asks for. At most a handful of these caches exist at once and GitHub drops the ones not read for seven days, so they stay far inside the repository's 10 GB.

### What was considered

- **Setting it in `.cargo/config.toml` (`[env]`)**, which would cover every test on every machine in one line. Rejected: the value would have to be a path relative to the checkout, so a machine that keeps its build directory elsewhere (`CARGO_TARGET_DIR`, as the project's own build machine does, to keep builds off a slow disk) would get servers compiled inside the checkout. The helper's default follows the build directory wherever it is.
- **Editing each of the 18 files that build a server their own way.** Not needed for CI, which sets the variable for all of them, and it would touch 18 files other pull requests are changing. They can move to the helper as they are next changed.
- **Leaving each compiled server in the shared folder**, so a second build of an unchanged program would find it there. Rejected: it finds nothing today, because every build writes the generated program again and cargo compiles it again, and the folder would grow by one server for every project and every test.

## The three tiers

This is a build and test change; no tier's behavior changes. The one cross-tier point: a built server is how the interface, the backend and an assistant's actions run in native code, and 82 test files hold that the built server answers as `corvid serve` does. Those tests are what make "runs on the interpreter and in native code" checkable for every server feature, and their cost is what this lowers.

## Slices

1. **This slice.** `CORVID_SERVER_BUILD_CACHE`, honored by `corvid build --target server`; the tests' helper and CI use it; documented in the CLI reference, the book and `CONTRIBUTING.md` as something a developer can set.
2. **A developer gets it without setting anything** (open, on the [backend and AI roadmap](../backend-ai-roadmap.md)). The default would be a folder in the user's cache directory. It is not in this slice because it needs two decisions this slice does not:
   - *Builds take turns.* Two server builds on one machine, such as a CI job building several services side by side, would wait on one folder's lock where today they run together. After the first build each wait is the quarter-minute of one program's compile, but the first build is the full compile and everything else waits behind it.
   - *Where it is not wanted.* An image build (`corvid deploy`) that builds inside a container would write a cache into a layer that is thrown away. A full or read-only cache folder has to fall back to the project's own folder and say so, since the developer did not choose the folder; with the variable set by hand, a refusal is right, because they did.
3. **The generated program ships with a lockfile** (open, on the same list). Today it has none, so cargo picks each library's newest matching version on the day of a project's first build. Two consequences: the same Corvid release builds different servers on different days, and a shared folder only helps two builds that happened to choose the same versions. A lockfile written by the release makes both exact, and lets the CI cache's key be the lockfile and not the week. It is its own slice because it has its own decisions: the lockfile names the package, which differs per project, so it is written from a template; a program with a `live` route has more libraries, so there are two; a lockfile pins versions that may need a newer Rust than the developer has, where today cargo picks ones their Rust can compile; and someone has to refresh it and check it for known vulnerabilities at each release.

## Out of scope

- The other nested cargo builds in the tests (the `corvid-test-tools` release build in each shard, and the tests that run `cargo run -p corvid-cli` into a build directory of their own). They are listed in the dev-log entry with what each costs to read; none is changed here.

## Stability

Nothing a program or its data depends on changes ([what may change](../stability.md)). A build with the variable unset runs the command it ran before. The variable is new, so no existing setting changes meaning.

## Measured after

Same machine, same day, same ten binaries, compiled with the helper change and run with `CORVID_SERVER_BUILD_CACHE` naming one folder. The load of other sessions is in these numbers too.

| What ran | Runs | Before | After |
| --- | --- | --- | --- |
| One test that builds one server, shared folder empty | 1 | | 87.5 s |
| The same test, shared folder filled | 2 | 93.2 s, 80.8 s | 24.5 s, 24.1 s |
| Ten test binaries back to back (11 tests, 13 server builds), shared folder filled | 1 | 1,193.5 s | 357.2 s |

In the group, eight of the ten binaries build one server; seven of those took 23.4 to 27.1 s (81.6 to 142.2 s before). The eighth, `an_error_case_is_answered_with_its_status`, took 83.4 s for a reason not found (35.4 s the next time it ran, under more load). The binary with two servers took 41.1 s (155.0 s before) and the one with three took 59.6 s (234.0 s before): their builds now take turns on the folder, and still finish sooner than when each compiled every library at once on four cores.

A run of the ten binaries starting from an empty folder was cut short, because another session cleared test binaries from the build directory part-way: its first binary, two tests that compiled the libraries between them, took 166.4 s, and the next three took 86.4 s (three servers), 35.4 s and 35.6 s while the machine's load rose to 13. No total is given for it.

So the first server build of a run costs what every build cost before, and each later one costs under a third of that. What is left is the program's own compile and the test's own work, which sharing does not touch.

These runs were taken before the build removed each program's own compile from the shared folder. With the removal, a `corvid build --target server` with the libraries compiled took 24.4 s and 25.3 s (two runs; 24.2 to 28.1 s in four runs before it), so it is the same within the noise.

### In CI

The first two runs of this change on a pull request (52110169012 and 52121129370, 2026-12-27), each with the shared folder empty at the start because no cache exists until `main` has saved one, against run 52055832103 on `main` the same day. A runner's speed varies from run to run, as the six `cli` times above and the two runs here show.

| | Before (`main`) | After, first run | After, second run |
| --- | --- | --- | --- |
| `workspace tests (built-programs)`, whole job | 27 min 42 s | 10 min 15 s | 12 min 47 s |
| its `cargo test` step | 23 min 53 s | 7 min 43 s | 8 min 27 s |
| `workspace tests (cli)`, whole job | 148 min 5 s | 87 min 16 s | 70 min 30 s |
| time inside its test binaries, added up | 140.3 min | 81.1 min | 64.9 min |
| of that, the binaries that build a server | 117.8 min (80 binaries) | 47.5 min (82 binaries) | 36.6 min (82 binaries) |

Across the six earlier runs the `built-programs` job took 27 min 42 s to 34 min 33 s and the `cli` job 91 to 165 minutes. The `cli` job stays the longest job of a pull request: what is left in its server tests is each program's own compile and the tests' own work, and about 30 minutes are tests that build no server (33.6 and 28.3). The first run failed on one test, the new one that reads cargo's lines, which CI prints in colour; it now asks cargo for plain lines, and the second run passed. Every other test in the shard passed in both.
