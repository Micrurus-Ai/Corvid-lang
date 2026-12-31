# A built server uses the library versions Corvid ships

Readiness 645, found by reading the code on 27 December and met on the 30th. `corvid build --target=server` compiles a small Rust crate around the handlers, and that crate had no lockfile. Cargo took whichever versions were newest at that moment. On the 30th `syn` 3.0.14 was published between the two builds of one test, and the second build compiled what the first had not.

For a user that meant that one program and one Corvid could give a different server from one day to the next, that a library's bad release would break every build at once, and that nobody could say what a deployed server held.

## What changed

- Corvid holds two lockfiles, for a program with a live page and without one. The build writes the right one beside the crate and builds with `--locked`, which refuses to change it.
- They are written by a test from the manifest the build itself renders, leaving out versions that need a newer Rust than Corvid does. The same test holds each lockfile to that manifest, so a library added to one and not the other is caught.
- The daily dependency check reads both, with `cargo audit` and with `osv-scanner`. On the day they were made, `cargo audit` found nothing in either.

## Decisions

- **Two lockfiles, not one.** One would make every server compile the libraries of a live page.
- **A fault in a library now needs a Corvid release to fix.** That is the cost. Before, a rebuild might have picked up a fix, or a new fault, and nothing said which. The daily check says when a release is needed.

## Tested

On Linux: servers with and without a live page build from the lockfiles and answer, in six tests. Not tested: Windows and macOS, and the changed workflow, which runs on GitHub.
