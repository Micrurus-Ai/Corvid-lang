### The stability page is decided

**Decided by the owner, 2026-12-11:** do as the most established languages do. `docs/stability.md` is no longer a draft.

**What it now promises, and whose practice each rule is.**
- Old syntax, commands and flags keep working with a warning for at least two releases and at least six months, and `corvid fmt` rewrites them (Python and Django give two releases; the floor in months is there because releases are not on a fixed calendar).
- Databases and traces written by any release from the release after 0.2.1 on are read by every later one (SQLite, Protocol Buffers, PostgreSQL's upgrade tool).
- Release notes in the repository, published on the releases page (Rust, Go, Python, TypeScript).
- The owner approves a change of meaning in writing, after it is run against every example, recipe and reference application here (Rust's run against public packages).
- 1.0 intends the Go and Rust promise: what compiles on 1.0 compiles on every 1.x; a break is an edition a project opts into.

**What this replaced.** The first draft promised one release of warning and one release back for data.

**What it costs, and what is not built.**
- The data promise is held by a collection of databases and traces that each release adds to and every later release must read in CI. It does not exist; the page says the promise starts with the release after 0.2.1. Filed.
- Six months of warning means a rename carries its old spelling for half a year.
- An announcement list and a website page wait for the website; both are hosting decisions.

**Not tested.** A page of policy. Nothing yet checks that a release keeps these rules; the collection above and an upgrade preview are the first two checks, filed with it.
