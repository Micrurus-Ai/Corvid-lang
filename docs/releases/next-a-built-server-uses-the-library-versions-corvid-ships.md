# A built server uses the library versions Corvid ships

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Changed

**`corvid build --target server` uses the same Rust libraries every time.** Each was taken at whichever version was newest on the day of the build, so the same program could give a different server a day later. Corvid now ships the exact versions, and `target/server/Cargo.lock` lists them. A new version of a library reaches your servers with a new release of Corvid.

**What to do:** nothing. The first build on this release may download and compile libraries again.
