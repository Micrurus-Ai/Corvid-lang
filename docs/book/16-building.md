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
| HTTP wrapper for a native entry agent | `corvid build src/main.cor --target server` | Server executable under `target/server/` and handler under `target/bin/` |
| Portable web application | `corvid build src/main.cor --target web` | `target/web.tar` |
| Shared library | `corvid build src/api.cor --target cdylib --header` | Platform shared library and C header under `target/release/` |
| Static library | `corvid build src/api.cor --target staticlib --header` | Platform static library and C header under `target/release/` |

Native executables, servers and libraries link with a C compiler: `cc` on macOS and Linux (`xcode-select --install`, or `build-essential` on Debian and Ubuntu), and Visual Studio Build Tools with the C++ workload on Windows. `corvid doctor` says whether one is installed. Rust is not needed, except to build a server: `corvid build --target server` compiles a small Rust program around your handlers, refuses without Rust and gives the line that installs it, and the server it builds runs without Rust. Without a C compiler `corvid run` still runs your program, on the interpreter, and says so; only `corvid build` and `corvid run --target native` need one.

**Not yet on Windows on Arm.** There, a native build is refused by name: the code generator cannot yet write Arm code into a Windows object file. `corvid run` runs the same program with the interpreter, and the WebAssembly and web targets work. Native builds on Windows on Arm are on the roadmap.

The WebAssembly target produces a standard module that a browser or Node.js can instantiate. The generated JavaScript loader handles Corvid strings and host imports. Contributors can run `cargo test --locked -p corvid-codegen-wasm` to exercise the allocator, string ABI and interpreter parity with Wasmtime.

Use `corvid serve src/main.cor` for a source application with typed `server`
routes, forms and streaming handlers. Use the web target to distribute that
application with its compiled browser handlers. The server build target wraps
a native entry agent in an HTTP server and uses Cargo to build the wrapper.
The wrapper forwards application requests to the compiled entry agent. A file can also declare HTTP routes. The compiler checks those routes before building the entry agent. Each project compiles the wrapper's Rust libraries in its own `target/server/target`; set `CORVID_SERVER_BUILD_CACHE` to a folder and every server build that names it compiles there, so the libraries compile once. Corvid copies the finished wrapper into the application's `target/server/` directory. Use `corvid serve` to dispatch requests to declared routes.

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
