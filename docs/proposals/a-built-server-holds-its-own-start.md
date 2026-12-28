# A built server holds its own start

Status: built 2026-12-28. Readiness item 720.

## What is wrong

A server's start is a lock that says the server is alive. Every Corvid
server takes one (`corvid_runtime::unanswered_calls::ServerStart`).

- Each record of a call says which start last worked on it.
- When a server starts, it ends as "stopped" every pending call whose
  start's lock is free, because that server is gone.
- A start whose lock is held belongs to a server that is still running, so
  its calls are left alone.

`corvid serve` holds its own lock. A built server's parent process carries
no runtime, so a runner holds the lock for it
(`build/server_start_template.rs`):
1. The parent starts a runner with `CORVID_SERVER_START_HOLD=1`.
2. The runner takes the lock, ends the calls of ended starts, prints the
   start's ID, and holds the lock until its standard input closes.

When the parent is killed, its pipe to the runner closes, but the runner
lets go only when it next reads. In that moment the killed server's lock
is still held. A server started on the same data directory then sees the
killed server as alive and leaves its pending calls. The next start after
that ends them. On an idle machine the window is well under a
millisecond. A supervisor that restarts at once on a loaded machine can
fall into it, and the person's record of a call then says `pending` for
the whole of the next run.

## The design

The parent takes the lock itself, using the runtime's own lock code. That
code is written into the built server as text, as `answer_headers.rs`,
`route_path.rs` and `asset_cache.rs` already are. The operating system
lets go of a lock when the process holding it ends. Once the parent holds
the lock, the lock ends the instant the server does, and the window is
gone.

The parent cannot run what needs the runtime. Ending calls needs the
activity store, so a runner still does that work, now as two short runs
instead of one long one:

| When | What the parent does | What a runner does |
| --- | --- | --- |
| Start | Takes the lock in `<data dir>/server-starts/<id>.lock`, then sets `CORVID_SERVER_START=<id>` for every runner. | One run with `CORVID_SERVER_START_END_ENDED=1`: ends the calls of every start whose lock is free (`end_calls_of_ended_starts`), and exits. The parent's own lock is held, so its own start is never one of them. |
| Stop on purpose | After its requests have stopped, starts one more runner. | One run with `CORVID_SERVER_START_END_OWN=1`: ends the calls this start cut off (`end_calls_of`), and exits. Only then does the parent let go of its lock and exit. |
| Killed | Nothing: the operating system lets go of the lock at once. | Nothing: the next start's first run ends this start's calls. |

### One copy of the lock rule

`process_lock.rs` uses only the standard library (`File::try_lock`).
`live_process.rs` needs one more thing: a random name. Today that comes
from `corvid_crypto::fill_random`. The plan:

- Give `live_process.rs` a draw of 16 random bytes as a function it is
  passed. The runtime passes `corvid_crypto::fill_random`.
- Embed `process_lock.rs` and `live_process.rs` in the built server
  (`PROCESS_LOCK_SOURCE` and `LIVE_PROCESS_SOURCE`, as `include_str!`
  constants beside `ANSWER_HEADERS_SOURCE`). The built server passes
  `getrandom::fill`.
- Add `getrandom` to the built server's dependencies. It is a new
  download for a built server: nothing the server uses today brings it in.
  `ed25519-dalek` 3 does not, as checked in `Cargo.lock`. It is the crate
  the Rust ecosystem uses to read the operating system's random source,
  and it is small, with no dependencies of its own beyond the platform's
  system interface. A change to what a built server depends on goes
  through a `full-ci` pull request.
- Not chosen: drawing the name from the standard library's hash seeds
  (`RandomState`). They are seeded from the operating system, but the
  standard library does not promise that, and a lock name that two
  servers could share would be a silent bug.

The hex encoding of the name is seven lines, written in `live_process.rs`
itself so that the embedded text needs nothing else. The runtime's
`corvid_hex` stays for everything else.

Alternatives considered:
- **The runner draws the name and the parent takes the lock with it.**
  This keeps randomness in the runtime, but between the runner's answer
  and the parent's lock, the name exists with no one holding it.
  `forget_ended` could remove its file in that moment. `LiveProcess::open`
  is built to close exactly that gap, so its own code should take the
  lock.
- **The runner holds the lock and checks the parent is alive by polling.**
  This narrows the window instead of closing it.
- **A lock taken through a file descriptor the runner inherits.** This
  works on Unix but not on Windows, where an inherited handle keeps the
  lock alive after the parent dies.

### What does not change

- What a person sees: a call cut off by a stop or a kill is recorded as
  stopped, as today.
- `corvid serve`: it already holds its own lock and calls the same runtime
  functions. No answer under `corvid serve` changes.
- The data directory's layout, `server-starts/<id>.lock`, which an earlier
  release's server can still read.

## The three tiers

- **Backend:** a server that was killed and restarted in the same instant
  no longer leaves the killed server's calls pending.
- **Interface:** a person's activity page stops showing such a call as
  `pending` for a whole run.
- **AI:** an assistant reading a person's activity gets the call's true
  state on the first run after a crash.

## Test

`a_killed_built_server_s_calls_end_at_the_next_start` (CLI). As built, it
asserts the race directly: the moment the killed server is reaped, its
start's lock is free. That holds every time now, so one kill is enough.
The old runner, with a 300 ms pause added before it let go, failed that
assertion. The pause was added locally and is not in the code.

As proposed:
1. Start a built server with a data directory and make a call that waits
   for approval, so it is pending and held by this start.
2. Kill the server's parent with SIGKILL and, with no pause, start a new
   built server on the same data directory.
3. The new start's first run ends the call. Its record says it was stopped
   by the server, on the first start, every time.

The test runs the kill and restart 20 times. With today's runner holding
the lock, at least one of the 20 should leave the call pending. A
deliberate delay in the runner's read, behind a test-only setting, makes
the failure certain before the fix. After the fix the lock is the
parent's, so no delay can produce it.

## Slices

One slice. It touches `live_process.rs` and `process_lock.rs` (runtime,
shared), `server_start_exports.rs` and the server start template
(Mac's), and the built server's dependencies.
