# A built server's traces name their program

Readiness item 357, the native half of #1251.

## What was wrong

`corvid serve` names the program in each request's trace, by the way from the trace directory to the source, so `corvid replay <trace>` needs no `--source`. A built server, and any built program whose `traces:` block records, named none. A request from a deployed server could not be replayed without being told where its source was.

## What changed

- `IrFile` carries `source_path`, the program's root file as a full path, set by the driver beside `root_dir`.
- The `traces:` declaration a compiled program embeds carries that path. At start, a built program names its runs by the way from the declared directory to it, through `trace_directory::declared_trace_source`. A source that a command names (`corvid run` sets `CORVID_TRACE_SOURCE`) still wins, and a run written to a path the operator chose names nothing from the declaration.
- `source_for_trace` moved from `corvid-driver` to `corvid_runtime::trace_directory`, so the built program and `corvid serve` call one function. The driver re-exports it.

Found on the way: `source_for_trace` compared the two paths as written. On macOS, `/var` is a link to `/private/var`. A way from a trace directory written one way to a source written the other climbed the wrong number of directories, because `..` follows the real directory, and led nowhere. Both sides are now taken as the file system finds them, links followed. A directory not made yet is its nearest existing parent's real path with the rest added.

## Tested

- `serve_request_traces::a_requests_trace_replays_without_being_told_its_program` now runs on `corvid serve` and on a built server. On each, the header names `../…/main.cor`, and `corvid replay <trace>` from an unrelated directory gives the recorded answer. The built server named no program before.
- `trace_directory::a_way_through_a_linked_directory_reaches_the_program` covers three cases, each through a link to a deeper real directory: real source with linked traces, linked source with real traces, and a trace directory not made yet. With the old function it failed.
- These pass: `replay_finds_its_program`, `a_served_run_replays`, `test_traces_go_in_the_projects_target`, `c2_trace_integration` and `c3_replay_integration`, plus the library tests of `corvid-runtime` (1010), `corvid-driver` (304) and `corvid-vm` (340). `cargo check --workspace --all-targets` is clean.

## Not tested

- A built server moved to another machine. Its traces name the way to the source on the machine that built it, as a moved `corvid serve` project's do, and a replay there needs `--source` if the source is elsewhere.
- Windows paths. `canonicalize` gives a `\\?\` path there. Both sides get the same form, but no Windows run checked it.
