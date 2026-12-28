# A built server runs only the route runner it checked

Status: built 2026-12-28. Readiness item 752.

## What is wrong

A built server's parent compares its route runner's SHA-256 with the one
it was built with, once, before it listens (`check_handlers` in the
server's source, `build/server_render.rs`). After that, every request,
every check and every background run starts the file at that path again,
in 24 places across the server's source and its templates, each
writing `Command::new(HANDLER)`. A runner replaced while the server runs is started unchecked. That can happen through
another `corvid build` into the same folder, through a copy by hand, or
through a deployment that swaps files under a running process. The new
runner runs with whatever code and build mark it has.

The checksum is what holds a server to the runner it was built with
(readiness 740 rests on it). It should hold for every process the server
starts, not only at the first.

## The design

Every start of the runner goes through one function,
`handler_command() -> io::Result<Command>`. It:

1. Reads the runner's metadata: its size, its modified time and, where
   the system has one, its file identity (device and inode on Unix). This
   is one `stat`, about a microsecond.
2. If they equal the metadata recorded when the checksum last matched,
   it returns the command.
3. Otherwise it hashes the file again. If the checksum still matches (the
   file was touched or copied over with the same bytes), it records the
   new metadata and returns the command. If the checksum differs, it
   refuses: "this server cannot run its handlers: the handlers at `…` are
   not the ones it was built with, so another build replaced them; build
   the server again with `corvid build --target server` and start it
   again". A request is answered `500`
   as a runner that cannot start is answered today, and the reason is in
   the server's log line for that failure. The stamp of a refused runner
   is kept too, so a server whose runner stays replaced does not hash it
   again for every request.

`check_handlers` at start records the first metadata, so there is one
rule and one place that knows what "the runner it was built with" is.

### Why not the alternatives

- **Hash before every start.** A runner is tens of megabytes. Hashing it
  for each request costs milliseconds per request, for a case that almost
  never happens. The metadata check makes the common case free and keeps
  the hash as the proof.
- **Copy the checked runner somewhere private and run the copy.** A
  runner finds its tools library, its Python, its models and its recorded
  answers beside itself (`current_exe`), in six places in the runtime. A
  copy elsewhere would find none of them. Teaching the runner a second
  home through the environment is a wider change, and a copy also doubles
  the disk a server uses.
- **Run from an open file (`fexecve`).** Linux only, and not on macOS or
  Windows. A rule that holds on one system is a narrowing, not a design.

### What the metadata check does not catch

Someone with write access to the runner who keeps its size, its modified
time and its file identity (on Windows, its size and modified time
alone) can replace its bytes unseen until the next start. That person can already change the server itself, so the check is
not a security boundary against them. It catches what happens by
accident, which is every way a replacement happened in this repository.

## The three tiers

Nothing for the interface or an assistant: what each sees is unchanged,
except that a server running a runner it was not built with now answers
`500` with a sentence that says why, instead of running it.

## Stability

A server whose runner was not replaced behaves as before. A server whose
runner was replaced under it refuses where it used to run the new file.
That is a new refusal of something never promised, and it goes in the
release notes.

## Slices

One slice: the function, the 24 places moved to it, and the test that
replaces the runner under a running server and expects the `500` and the
line on standard error, then puts the right runner back and expects the
route to answer again.

Out of scope: `corvid serve`, which runs no separate runner.
