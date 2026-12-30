# Old traces go while nothing is recorded

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A server now deletes traces past the program's `keep:` even when it is told not to record in that folder.** With `CORVID_TRACE_DISABLE=1` or `CORVID_TRACE_PATH` set, `corvid serve` and a built server left every old trace where it was, for as long as they ran that way. Traces hold what people sent.

**Who is affected:** a program with a `traces:` block whose server ran with either setting. Its `location:` folder may still hold traces older than `keep:`.

**What to do:** start the server on this release, and they are deleted: by `corvid serve` when it starts, and by a built server at its first request. If you want to keep an old trace, copy it out of the folder first. If the program is no longer run, delete the folder yourself.
