### Two commands to the board

**Why.** The fourth of the seven limits the owner asked to remove before private testing (market readiness item 141). After `corvid new board` a person ran four more commands and filled in a page before seeing the board the film had just shown them.

**What this change does.**
- `corvid new board` leaves a project that is ready to serve. After writing the files it runs `corvid migrate up` and the seed in the new project, as the same `corvid` that is running, and says so: "with its local database and two cards to start with".
- It prints two steps: `cd board` and `corvid serve --dev-sign-in`, then the application's own address, where a browser that is not signed in is taken to the sign-in page.
- If either step fails, the project is still made; the command says which step failed and why, and prints both to run by hand.
- The board's seed adds its two cards only to an empty board. Run twice, it used to add them twice.
- The command itself is unchanged, as the owner decided on 2026-12-14.

**Decisions.** In the proposal: `corvid serve` still does not apply migrations (starting a server must not change a database's tables); the role is still ticked by the person (authority is chosen, not handed out); `--dev-sign-in` is still typed. A new project's own local file, made once from its own migrations at the moment the project is made, is a different act from migrating on a start.

**Found while doing this.** I printed the application's address expecting one redirect to the sign-in page. There are two: to the declared provider's sign-in, which under `--dev-sign-in` sends on to the development page. The test now follows a browser's redirects to where it ends, in place of assuming one hop.

**The cost.** The board is 250 lines, up from 248, for the seed that can be run again.

**Tested.** The printed-steps test: no step is printed before serving; the project says it was made ready; the seed run again adds nothing; a browser opening the printed address arrives at the sign-in page; the board opens with exactly two cards. Every test that makes a new project (118) passes, and the three recording checks.

**Not tested.** The failure path (a step that fails while the project is being made) has no test: it prints the cause and the two commands. A project made on Windows, where the running program is `corvid.exe`.
