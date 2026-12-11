### Wording and one wrong code the first AI tester tripped on

**Why.** On 2026-12-11 a Claude session with no knowledge of Corvid ran the outsider brief against the installed 0.2.1. Most of what stopped it is already fixed on `main` and not in that release. These are the things it reported that were still wrong on `main`.

**What changed.**
- *The editor showed a different code from the command line.* The language server found a diagnostic's code by scanning its message for something shaped like one. Four warnings carried an old code in their message text (`W0270`, `W0280`, `W0290`, `W0300`) and declare another (`W0901`, `W0902`, `W0202`, `W0701`), so `corvid check` printed `[W0202] warning: W0290: ...` and the editor showed `W0290`. A diagnostic whose message held no code got none in the editor at all. The server now uses the code the compiler declares, and the four messages no longer carry a second one.
- *`corvid serve --help` said most routes return 501.* That was true many slices ago. It now says what is served.
- *The interpreter notice named an internal task* (`until native tables land (B09 P6)`) and two refusals told the reader to use `--tier interp`, a flag that does not exist. They now say native tables are planned and name `--target interp`.
- *`docs/guides/auth.md` gave flags the key commands do not have* (`--tenant-id`, `--service-actor-id`, `--old-key`, `--key-hash`). It gives the real ones.
- *Three book chapters were missing from the indexes.* `docs/README.md` stopped at Replay; both indexes left out "Talking to the outside world".

**Decisions.**
- *The declared code, never the message.* A diagnostic's code is declared so that rewording a message cannot change it; reading it back out of the message undid that.

**Tested.** The language server's, checker's and driver's unit tests (902) and the CLI reference and docs drift tests pass. The generated error reference is regenerated. The key commands' flags were read from each command's `--help`.

**Not tested.** No test runs `corvid serve --help` or checks the auth guide's commands against the binary; the test that checks documented flags covers the CLI reference only. Filed.

**Found and filed, not fixed here.** Other refusals still name internal slices (`Phase 21 slice 21-inv-E-4`); the approval prompt on the command line guesses a risk from the action's name and states it as fact; no page says how an API key is presented to a route. Each is on the list with the tester's other findings.
