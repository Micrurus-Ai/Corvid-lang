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

The tests run on five runners at once, as the jobs `workspace tests (cli-1)`, `(cli-2)`, `(cli-3)`, `(native)` and `(rest)`. What each runs is written once, in `.github/scripts/workspace-test-shard.sh`:

| Shard | What it tests |
| --- | --- |
| `cli-1`, `cli-2`, `cli-3` | `corvid-cli`'s test files, dealt evenly by `scripts/test_shard.py`; `cli-1` also its unit tests, `corvid-abi` and `corvid-differential-verify` |
| `native` | `corvid-host-compliance-tests`, `corvid-codegen-cl` |
| `rest` | every other package |

`rest` names its packages by excluding the other shards', and a new `corvid-cli` test file is dealt to one of the three, so neither needs the script edited. `scripts/test_merge_queue_checks.py` holds the names in `ci.yml` to those the script knows. `cargo test --workspace` is the one result of them all: it passes only when every shard passed, and it is the check the branch protection rule requires and the later jobs wait on.

For a change to documentation alone, the `native` shard skips its steps and passes at once, since it reads no documentation. The others still run, because they compile the examples in every page and hold the generated references.

Run as one job the tests took about 39 minutes, 28 of them running test binaries one after another. Split, the slowest shard decides the wait. The first split measured 12, 17 and 26 minutes and was rebalanced. By 2026-12-17 `cli` had grown to 30 to 46 minutes against about 20, 13.5 of them in `native_routes`, so the built-program tests got a shard of their own. By 2026-12-31 `cli` ran 93 minutes of tests, so its files are dealt to three shards: those that build a program first, one to each in turn, and then the rest. By that run's timings the three take 30 to 33 minutes. If they grow slow again, raise `cli_parts` in the script and add the name to the matrix; if another shard does, move a package. The timings are in each job's log (`test result: ... finished in`).

To run one shard locally: `bash .github/scripts/workspace-test-shard.sh cli-1`.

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
