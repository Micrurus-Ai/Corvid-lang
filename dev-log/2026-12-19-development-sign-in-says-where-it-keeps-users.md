# Development sign-in says where it keeps its users, and the first-application chapter is brought up to the release

Two findings from the AI testers of 0.2.6-beta.1 (market readiness, items 211 and 212).

## Why

With `CORVID_SERVE_DATA_DIR` set, `corvid serve --dev-sign-in` keeps development users and sessions in `dev-sign-in.sqlite` there, and they survive a restart. Three texts still said otherwise: the start-up warning ("kept in memory only"), the `/auth/dev` page ("nothing it creates is stored") and `corvid serve --help`. `corvid auth actors`, run on a data directory that held only development users, said "run `corvid serve` with this data directory and sign in once first" to someone who had signed in.

The first-application chapter had fallen behind: its "Not yet" list said a refused form does not come back, and that a public page cannot tell who is signed in; it did not say what a program calling the application must send; its `approve` asked a keeper to approve writing off an item that does not exist; and its commands were spelled differently from the next steps `corvid new --web` prints.

## What changed

- **One sentence, said in two places.** `serve_auth::dev_sign_in::kept_where` says where development users are kept: in a named file, where they survive a restart and only a server started with the flag reads them, or in memory only. The start-up warning and the page both print it. It reads the file from `DevSignIn::store`, which `AuthContext::from_identity` sets to the file it opened, so the sentence cannot name a place the store is not.
- **The help says both**, since it cannot know which.
- **`corvid auth actors`, `grant` and `revoke`** on a data directory with a development sign-in store and no auth store say that the directory holds only development users, where they are kept, that the roles ticked on the page are the roles held, and that these commands act on people who signed in through a provider.
- **The chapter.** `written_off` checks the item before `approve`, and the text says why and why it looks again afterwards. A new section, "Call it from a program", says that a signed-in page answers a program `401` unless it sends `Accept: text/html`, and how a signed-in `POST` carries the CSRF token. Waiting requests need `CORVID_SERVE_DATA_DIR` to outlast a restart. "Run it" uses the commands `corvid new --web` prints, plus `corvid migrate` and `--dev-sign-in`, and says why those two are added. "Not yet" says precisely which refused form does not come back (one posted to a route), and no longer says a public page cannot tell who is signed in, which has been untrue since `requires anyone` routes were given `actor`.

## Decisions

- **The chapter was changed to match `corvid new`, not the other way round.** What `corvid new --web` prints is right for the starter program, which has no table and no `identity` block. A new test runs `corvid new shelf --web` and holds the chapter's "Run it" block to each printed line.
- **The message for `corvid auth` does not offer to list development users.** Those commands never open the development store: a role given there would be one no real server reads, and the page already sets roles by ticking them.

## Found on the way

- A test's name said the page "stores nothing"; it is renamed for what it holds, that a development user never reaches `auth.sqlite`.
- The chapter's "Not yet" list also said a field's label cannot be chosen. `shown as` does that, so the chapter uses it for one field and the line is gone. Item 182 on the market-readiness list still says labels cannot be set; its other half (`required` for a rule of one's own) was not looked at, so the item is left open and should be re-read.
- Two worktrees that share one build directory share `target/debug/corvid`, the binary the integration tests start. The first run after the fix tested another build's binary and failed as if nothing had changed. Not fixed; whoever runs two builds at once should know.

## Tested

On Linux (WSL), narrow runs only.

- `serve_dev_sign_in` (9 tests). The two new tests that start a server and read `--help` were seen to fail against the old binary and pass against the new: the warning and the page name `dev-sign-in.sqlite` and "survive a restart" with a data directory and "memory only" without, and the help says both.
- Unit tests in the `corvid` binary: `where_users_are_kept_is_said_for_a_file_and_for_memory`, `a_data_directory_with_only_development_users_says_where_they_are_kept`, the other `auth_cmd::roles` tests, and the reader-page command tests, which parse every command the chapter shows.
- `the_first_application_chapter_runs_what_corvid_new_prints`: passes. It was not seen to fail against the old chapter.
- The chapter's program, taken from the chapter by a script and run as the chapter says: `corvid check`, `corvid test src/main.cor` (2 passed), `corvid migrate plan` and `up`, then `corvid serve src/main.cor --listen ... --dev-sign-in`. `GET /keeper` answered `401` with `{"error":"authentication required"}`, and `303` to the sign-in page with `Accept: text/html`. A form posted to `add_item` with a bad address came back `400` holding the name typed and the `else` sentence. A signed-in `POST` to `write_off` without the header was `403` with the sentence that says what to send; with it, item 999 answered "There is no such item" at once and item 1 answered `202`. `corvid auth actors` on a data directory with only a development user printed the new message.

## Not tested

- The whole test suite; CI runs it.
- The chapter's steps in a browser: the hidden CSRF field being filled by the page's script, and approving at `/__approvals`, were not driven here. Other tests hold them.
- That a waiting approval survives a restart with `CORVID_SERVE_DATA_DIR`, as the chapter now says: taken from the approvals chapter and the server's start-up line, not run again here.
- Windows and macOS.
