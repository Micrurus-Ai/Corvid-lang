# Building and targets

## Running a program

`corvid run src/main.cor` selects an execution tier. It uses native compilation
when the entry point and its calls fit the native CLI boundary. It can select the
interpreter for programs that use executing standard-library tools or other
interpreter features. A `parallel:` block and a fan-out (`parallel for`) compile
natively. Force a tier when checking portability.

```sh
corvid run src/main.cor --target interp
corvid run src/main.cor --target native
```

The native CLI handles arithmetic, common list operations, string-keyed maps,
supported Option and Result patterns and user-defined sum values within the
program. It also supports a subset of callbacks and captured values. Native
entry points have their own argument and result limits. A forced native run
reports unsupported code. Browser handlers and exported library functions have
separate type and host-call boundaries.

Native runs store compiled executables under `target/cache/native`. Repeating an unchanged run can reuse its executable. Changes to imported Corvid source, a linked tools library, or the C runtime sources and headers built into the CLI select a new cache entry. Rebuilding Corvid after changing its Rust native backend also selects a new entry, even when the compiler's package version stays the same. The backend fingerprint depends on its source and target. Moving identical sources and Cargo output to different directories preserves that fingerprint.

## Building an artifact

Run the command from the project root. `corvid check src/main.cor` checks the
program. `corvid build` prints the paths it writes.

| Target | Command | Output for the example |
|---|---|---|
| Native executable (the default) | `corvid build src/main.cor` | `target/bin/main` (`main.exe` on Windows) |
| WebAssembly | `corvid build src/main.cor --target wasm` | `target/wasm/main.wasm`, JavaScript loader, TypeScript declarations and a manifest |
| A server that runs the program's routes and actions | `corvid build src/main.cor --target server` | `target/server/main_server` (`main_server.exe` on Windows), and the route runner it starts, `target/bin/main-routes` (`main-routes.exe` on Windows) |
| Portable web application | `corvid build src/main.cor --target web` | `target/web.tar` |
| Shared library | `corvid build src/api.cor --target cdylib --header` | Platform shared library and C header under `target/release/` |
| Static library | `corvid build src/api.cor --target staticlib --header` | Platform static library and C header under `target/release/` |

Native executables, servers and libraries link with a C compiler: `cc` on macOS and Linux (`xcode-select --install`, or `build-essential` on Debian and Ubuntu), and Visual Studio Build Tools with the C++ workload on Windows. `corvid doctor` says whether one is installed. Rust is not needed, except to build a server: `corvid build --target server` compiles a small Rust program around your handlers, refuses without Rust and gives the line that installs it, and the server it builds runs without Rust. Without a C compiler `corvid run` still runs your program, on the interpreter, and says so; only `corvid build` and `corvid run --target native` need one.

**Not yet on Windows on Arm.** There, a native build is refused by name: the code generator cannot yet write Arm code into a Windows object file. `corvid run` runs the same program with the interpreter, and the WebAssembly and web targets work. Native builds on Windows on Arm are on the roadmap.

The WebAssembly target produces a standard module that a browser or Node.js can instantiate. The generated JavaScript loader handles Corvid strings and host imports. Contributors can run `cargo test --locked -p corvid-codegen-wasm` to exercise the allocator, string ABI and interpreter parity with Wasmtime.

A program with a `server` block or actions runs two ways. `corvid serve src/main.cor` runs it from its source, and is what you use while you write it. `corvid build src/main.cor --target server` builds it into a server of its own, described in the next section. The web target packages the source with its compiled browser handlers, to be served with `corvid serve` somewhere else.

## Building and starting a server

`corvid build --target server` builds a program's routes and actions into a server that runs without `corvid` on the machine. The server listens, matches each request to the route or action that declares it, and runs that handler as native code. It answers the addresses `corvid serve` answers: the program's routes, `/actions/<name>`, sign-in, approvals, a person's activity, and `/mcp` for an assistant. The [CLI reference](../reference/cli.md#built-servers) lists each one, and the few kinds of route a server build still refuses, by name.

Build it, then start it, from the project's directory:

<!-- run as written by crates/corvid-cli/tests/reading_club.rs -->
```sh
corvid build src/main.cor --target server
CORVID_SERVE_STATE=memory CORVID_PORT=8080 ./target/server/main_server --dev-sign-in
```

A test runs these two lines on the [reading club](../../examples/reading_club/README.md) example, then signs in and uses the club's page. On Windows the server is `target\server\main_server.exe`, and each setting is set first, as `$env:CORVID_PORT = "8080"`.

### The build

**It needs Rust.** The build writes a small Rust program around your handlers and compiles it with `cargo`. Without Rust it stops before any work and prints the line that installs Rust. If `cargo` is there but does not run, as when rustup has no toolchain chosen for your home folder, it says so, with what `cargo` said; `rustup default stable` chooses one. A plain `corvid build`, and the server once built, need no Rust.

**The first build takes minutes.** It compiles the Rust libraries the server is made of, and the first time on a machine it downloads them from crates.io. Later builds reuse what was compiled, and still compile and link your program's route runner. Measured once each on one machine (a 4-core Xeon Silver 4208 under WSL2, Rust 1.98, a debug build of Corvid, 2026-12-27), with the libraries already downloaded: the first build of the [first application](21-your-first-app.md) took 1 minute 27 seconds, and the next build 1 minute 15 seconds. Five outside testers, each on a shared machine that also downloaded the libraries, waited five to seven minutes for their first build.

**Several projects can share the compiled libraries.** Each project compiles the server's Rust libraries in its own `target/server/target`, so a second project pays the first build again. Set `CORVID_SERVER_BUILD_CACHE` to a folder and every server build that names it compiles its libraries there, once. The [CLI reference](../reference/cli.md) says what the folder must be.

**What it writes.** The server is named for the source file: `src/shop.cor` gives `shop_server`.

| File | What it is |
| --- | --- |
| `target/server/main_server` | The server. This is the file you start. |
| `target/bin/main-routes` | Your program's handlers as native code. The server starts it for each request. |
| `target/bin/corvid.toml` | The project's `corvid.toml`, which the built program reads in place of the project's. The program starts only with the file it was built with, so a later build, or an edit, does not change its prices. To change a setting, build again, or name a file with `CORVID_CONFIG`. |
| `target/bin/answers/` | A copy of the project's `answers/` folder, when `corvid.toml` says `answers = "recorded"`. The server answers prompts from this copy, so an answer added to the project's folder later is used after the next build. See [recorded answers](../reference/recorded-answers.md#a-built-program-or-server). |
| `target/server/Cargo.toml`, `target/server/Cargo.lock`, `target/server/src/main.rs` | The Rust program the build wrote, to read if you want to see what the server is made of. |

To run the server on another machine, copy `target/server/main_server` and the whole `target/bin/` folder, keeping them where they are under `target/`: the server finds its route runner from where its own file is.

**A program that calls Python needs `target/lib/` too.** It holds Corvid's Python plugin, and the server does not start without it. The other machine also needs Python itself: see [which Python a built program uses](../guides/ffi-python.md#which-python-a-built-program-uses).

**Copy `migrations/` too,** into the folder you start the server in. A program with tables on SQLite reads it at each start, to check that it holds every change the program declares, and does not start without it. Bring the database there up to date with `corvid migrate up`, on that machine or against that database, before the server starts.

### Starting it

Start the server from the project's directory. A database whose `location:` is a relative path, such as `"shelf.sqlite"`, is read from the directory the server is started in; started somewhere else, the server says which file it looked for and does not start.

The server checks its settings before it listens. If one is missing or not valid it does not start, and names every one, all at once. Nothing is defaulted that decides where people's data is kept or who may sign in.

| Setting | Needed when | What it decides |
| --- | --- | --- |
| `CORVID_SERVE_DATA_DIR=<directory>` or `CORVID_SERVE_STATE=memory` | The program has a route or an action that needs a signed-in person | Where sign-ins, approvals and held requests are kept: in that directory, across restarts, or only while the server runs. One of the two, never both. |
| `CORVID_OAUTH_<PROVIDER>_CLIENT_ID` and `CORVID_OAUTH_<PROVIDER>_CLIENT_SECRET` | The program has an `identity` block, and the server is not started with `--dev-sign-in` | The account your application has with each provider it names, such as `CORVID_OAUTH_GOOGLE_CLIENT_ID`. |
| `--dev-sign-in` | You are trying the server on your own computer | Adds the page at `/auth/dev` where you sign in as any name with any declared role, as `corvid serve --dev-sign-in` does, and asks for no provider settings. The server refuses the flag unless it listens on this computer only. |
| `CORVID_PORT`, `CORVID_HOST` | You want another address than `127.0.0.1:8080` | Where the server listens. `CORVID_HOST=0.0.0.0` listens on every interface. |
| `CORVID_MODEL` and the provider's key | The program has a prompt and does not answer from recorded answers | Which model answers. The server says at start where model answers come from. |

`--dev-sign-in` is the one argument a built server takes. Everything else is set in its environment. The [authentication guide](../guides/auth.md) has the rest of sign-in.

**It is not listening the moment it starts.** It first checks its settings and its tables, and a program that calls Python starts Python. On the machine above the first application's server, which calls no Python, listened 0.4 to 0.5 seconds after it was started, over six starts; the outside testers' servers took about four seconds. When it is ready it prints its address:

```text
listening: http://127.0.0.1:8080
```

A script that starts the server waits for that line, or asks `GET /readyz` until it answers `200`. A request sent before then finds nothing listening.

## Comparing execution tiers

Run `corvid verify --corpus PATH` to compare the checker, interpreter, native execution and replay for each program in a directory. A program is a file that declares an agent; it is compiled with its imports and `corvid.toml`, as `corvid check` compiles it. A file with no agent is a module of the project and is verified with the programs that import it. Exit code 0 means all reports agree. Exit code 1 means the comparisons finished and at least one diverged. If a program cannot be verified, the command lists its path and reason, continues checking the other programs, and exits with code 2. With `--json`, a complete run writes the report array to stderr. An incomplete run writes an object containing `reports` and `incomplete`.

## Calling a compiled agent from Python

A Python program calls a Corvid agent through native code. Build the agent as
a shared library with its ABI descriptor, then generate a typed Python package
from the descriptor:

```bash
corvid build src/api.cor --target cdylib --abi-descriptor
corvid bind python <descriptor> --out bindings
```

The package calls the compiled agent directly, with the types its signature
declares. A Python service that calls a served Corvid application over HTTP
uses the generated Python client instead (`corvid contract sdk`). A program
native code cannot build yet runs with `corvid run` or `corvid serve`; the
native build names the part it cannot compile.

Corvid once built a Python translation of a program (`--target python`). That
target was retired: it could not express tables, decimals, time, conflicts or
most of the standard library, so a build that looked successful was a partial
translation.

## Libraries and host calls

The native allocator uses a shared heap and non-atomic reference counts. A multithreaded host must serialize calls that access the same native runtime heap, including releases.

A library needs an exported entry point. Save this example as `src/api.cor`
and use either library command in the table.

```corvid
pub extern "c"
agent twice(value: Int) -> Int:
    return value * 2
```

Use `--with-tools-lib PATH` to link native tools. Use `--abi-descriptor` on a
shared-library build for the ABI descriptor, or `--all-artifacts` for the
descriptor and header. To sign a shared library, supply `--sign KEY_PATH`.
Use `corvid build --help` for the options accepted by the installed version.
See the [native interop guide](../guides/ffi-c-rust.md) for the C calling and
ownership conventions.

## Web application bundle

Build a source-backed HTTP application and its compiled browser handlers with `corvid build src/main.cor --target web`. Extract `target/web.tar` and start the application with `corvid serve src/main.cor` from the extracted directory. See [Packaging an interactive application](19-browser-views.md#packaging-an-interactive-application) for the project layout and runtime requirements.

## Reproducible builds

```sh
corvid build src/main.cor --target=native
sha256sum target/bin/main
```

Build the same sources in a second project directory and compare the two hashes. Use the same Corvid compiler, runtime archive, target architecture and system linker for both builds. On Windows the executable is `target/bin/main.exe` and PowerShell's `Get-FileHash` computes its SHA-256.

Every file `corvid deploy package | compose | paas | k8s | systemd` writes lists the variables your program actually reads, and nothing else:
- its `secret(...)` names;
- its webhook, encryption and sign-in secrets;
- its database and traces locations, when they come from the environment.

Each variable is named with what reads it, and its value goes in the host's secret store: Compose's `.env`, `fly secrets set`, a Kubernetes Secret named `<app>-secrets`, or a systemd env file. The migration script migrates each database the program declares, at the location the program names.

Before deploying, `corvid ship --plan` prints what the deploy needs:
- each variable the app reads, marked set or `NOT SET` in your shell (a value is never printed);
- its databases, traces, sign-in providers and connector mode;
- whether its model answers are live;
- whether its evaluations have a committed baseline.

It ends with "Ready: nothing would stop this deploy" or a list of refusals, and deploys nothing. A project that answers model calls from recorded answers is refused, because a deployed app would serve canned answers.

`corvid ship --to fly --name <app> --access public|private --region <code>` deploys to Fly.io through Fly's CLI (`fly`, signed in with `fly auth login`), in your own Fly account. Before anything runs, it prints the plan and asks you to confirm; `--yes` answers for scripts.
- **Who may reach it:** `public` gives the app Fly's public addresses. `private` gives it none, so only your Fly organization's private network reaches it. There is no default.
- **Where it runs:** `--region` is a Fly region code (`ams`, `iad`, `syd`; `fly platform regions` lists them). Where the app and its data live is your choice, so there is no default.
- **Files it keeps:** a SQLite database and a `traces:` folder are files, and a deploy replaces everything in the image. So they live on a Fly volume mounted at `/data`, and each location must point there. Read the location from a variable, `location: env("LIBRARY_DATABASE")`, and deploy with `LIBRARY_DATABASE=/data/library.sqlite`. A relative path, or a value outside `/data`, is refused before anything is created.
- **The volume:** a volume is billed by size, so the first deploy of an app that keeps files states it: `--volume-size 1` creates a 1 GB volume, and `--volume-size existing` uses the one the app already has. An app with a volume runs on one machine, because a volume belongs to one machine. An app that keeps no files gets no volume.
- **Postgres:** a Postgres database is yours. Its URL comes from the variable in its `location:`, like any other secret; `corvid ship` creates no database.
- **Secrets:** they go to Fly's secret store on standard input, never as command arguments, so no process list or log shows them.
- **Later deploys:** the name, access, region and volume are remembered in `target/ship/fly.json`, so later deploys need only `corvid ship --to fly`.

For a host Corvid has no adapter for, `corvid ship --image-only` builds the image and publishes nothing. It writes the deploy package to `target/ship/package` and builds its Dockerfile with `docker` (or `podman`, through `CORVID_CONTAINER`). It then signs a statement, `image-attestation.dsse.json`, that ties the image's ID to the package it was built from. Signing uses the same `CORVID_DEPLOY_SIGNING_KEY` as `corvid deploy package`. Push the image to your registry yourself; `--tag <ref>` names it.

**Not yet:**
- `--rollback` is refused. It is planned.

A program that declares connectors must say how they run once deployed: `--connector-mode mock|replay|real`. Leaving it out is refused, because whether a deployed app reaches real providers is your decision, not a template's. A program that reads a secret whose name is computed at run time is refused too, since no deploy can set a secret nobody can name.

The Dockerfile generated by `corvid deploy package` selects the same release tag as the CLI that generated it. A CLI built from source uses its nightly tag when build metadata is available and the latest nightly otherwise. You can select a different release with `docker build --build-arg CORVID_VERSION=<tag>`.

The Linux application image includes Python 3.11, the shared library the Corvid CLI loads, and the Python runtime from the selected archive when present. Docker selects the AMD64 or ARM64 archive for the target architecture. To test a locally unpacked candidate, place its contents under `distribution/opt/corvid/` and pass `--build-context candidate=./distribution --build-arg CORVID_DISTRIBUTION=candidate` when building the generated Dockerfile.
