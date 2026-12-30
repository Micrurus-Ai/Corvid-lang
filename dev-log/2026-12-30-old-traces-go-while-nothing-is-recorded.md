# Old traces go while nothing is recorded

Readiness 1103, found while turning traces off was made to work for every command (#1605). A program that says `keep: 24 hours` promises that what people typed is gone after a day. With `CORVID_TRACE_DISABLE=1`, or with `CORVID_TRACE_PATH` naming a file, both servers stopped deleting as well as recording, so what was in the folder stayed for as long as the server ran that way. Someone who turns recording off to protect people kept their old inputs for longer.

## What changed

- `TraceDirectory::already_there` opens the declared folder only if it exists. A server that records elsewhere, or nowhere, uses it to delete what is past `keep:`. No folder is made to look in, and a location whose variable is not set has nothing to delete.
- `corvid serve` sweeps when it starts and each hour (`request_traces::sweep_while_serving`), as it does when it records there. A built server's runner sweeps at most once an hour, by the marker it already used.
- The folder must be as private as one to record in. A folder that belongs to another user is not touched, and the log says that the old traces could not be deleted.

## Decisions

- **A replay deletes nothing.** The trace being replayed may be an old one in that folder.
- **The file the operator names is never deleted for its age by a server that records in it,** because it is written to. If it lies in the declared folder and nobody has written to it for longer than `keep:`, it is past `keep:` like any other trace there, and goes.
- **A built program clears the folder however it is started,** `corvid run --target native` and a native job runner included, since the program carries its own declaration. The interpreter's `corvid run`, `corvid test` and job workers record under `target/trace` and do not read the block, so they leave the folder alone.

## Tested

On Linux: one program on `corvid serve` and as a built server, each with recording off and with a named file, with an old trace and a recent one in the folder. All four kept the old trace before the change, and only the recent one now. The tests of traces turned off on every command, of served traces and of the trace directory pass, and the workspace compiles.

## Not tested

Windows and macOS here; CI runs them. The replay of an old trace in the declared folder has no test of its own: the check that a replay deletes nothing was read, not run.
