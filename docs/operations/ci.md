# CI Matrix

Corvid's default CI workflow lives in `.github/workflows/ci.yml`.

## Runs that wait

`ci`, `demo-verify`, `app-deploy-smoke` and `reproducible-build` each run at most once at a time on `main`, with only the newest push waiting behind it. A push that arrives while one is waiting replaces it, and the running one always finishes. On a pull request, a new push cancels the stale run.

Every push to `main` starts about seven workflows, `ci` alone has about twenty jobs, and the free runners take about twenty jobs at once (five on macOS). Without this, a day of many pushes queued every run in full, and results fell hours behind the code (2026-11-30).

The nightly release is built once a day, at 02:37 UTC, not on every push: each build covers six platforms, two on the scarce macOS runners, and took about 60% of all runner time when it ran per push. A day on which `main` has not moved builds nothing. A version tag still releases at once, and a nightly can be cut sooner by running `release` by hand with `publish_release`.

What it costs: a commit whose run was replaced is not tested on its own. The newest commit's run covers it, because it contains every commit before it. When that run fails, the cause is one of the commits since the last green run; `git bisect` between the two finds it.

## `workspace-tests`

Runs the default Rust workspace checks without optional feature flags:

```text
cargo check --workspace
cargo test --workspace
```

This is the broad compile/test gate for the language platform.

The tests run on three runners at once, as the jobs `workspace tests (cli)`, `workspace tests (native)` and `workspace tests (rest)`:

| Shard | Packages |
| --- | --- |
| `cli` | `corvid-cli`, `corvid-abi`, `corvid-differential-verify`, and `cargo check --workspace` |
| `native` | `corvid-host-compliance-tests`, `corvid-codegen-cl` |
| `rest` | every other package |

`rest` names its packages by excluding the other two shards', so a new crate is tested without editing the workflow. `cargo test --workspace` is the one result of the three: it passes only when every shard passed, and it is the check the branch protection rule requires and the later jobs wait on.

Run as one job the tests took about 39 minutes, 28 of them running test binaries one after another. Split, the slowest shard decides the wait: the first split measured 12, 17 and 26 minutes, and was then rebalanced. If one shard grows much slower than the others, move a package between them; the timings are in each job's log (`test result: ... finished in`).

To run one shard locally, use its packages: `cargo test -p corvid-cli --lib --tests`.

## `python-features`

Runs the Python FFI runtime path that the default workspace tests do not cover:

```text
cargo test -p corvid-runtime --features python --tests -- --nocapture
```

The job pins CPython through `actions/setup-python` with `python-version: '3.11'`.
It verifies the PyO3 call bridge, GIL-bound execution, scalar/list/object
marshalling, traceback preservation, `python.call` / `python.result` /
`python.error` trace events, and sandbox-profile denials.

The job must stay separate from `workspace-tests` so default builds remain
Python-free while every push still exercises the optional Python integration.

## `platform-parity`

Runs on `ubuntu-latest`, `macos-latest`, and `windows-latest`.

Each matrix leg executes the platform installer, runs:

```text
corvid doctor
cargo test -p corvid-codegen-wasm --test wasmtime_parity
```

The parity command uses the WASM/Wasmtime harness because it exercises the
same generated module surface on all three operating systems while avoiding
the pre-existing Windows native `whoami` linker baseline. The separate Windows
runtime-record guard still covers the native record/replay path.
