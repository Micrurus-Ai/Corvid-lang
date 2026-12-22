# The nightly lookup says when GitHub refuses it

Found when `smoke (ubuntu)` in `test-installers` failed on `main` at b00b5a94d, and again when Desktop ran it again.

**What was wrong.** Three things.

1. `install.sh` with `CORVID_VERSION=nightly` reads the release list from GitHub's API without a token. It discarded a failed request (`|| true`) and then reported "no nightly release found". The real answer held 20 nightlies among the newest 30; run here, the same selection picked `nightly-2026-12-21-b52b549`. The request had been refused: GitHub answers 403 or 429 to more than 60 requests an hour without a token from one address, and a shared CI runner's address reaches that.
2. The message's advice to "Try `CORVID_VERSION=latest`" was in backquotes inside double quotes. The shell ran it as a command, which printed nothing, so the person read "Try  for the most recent stable".
3. The smoke job's source build depended on that unauthenticated request, so `main` went red whenever the runner's address had used it up.

**What.**

- A failed request is told apart from a list with no nightly. It stops with "GitHub's API did not answer <url> (curl exited 22)", says what the limit is, and gives the lines to paste. A list with no nightly among the newest 30 says that.
- Both messages escape their backquotes, so `CORVID_VERSION=latest` reaches the person.
- The smoke job finds the newest nightly with its own run's token (`gh api`), and builds that tag from source with this branch's `install.sh`. A pinned tag needs no API request: it is checked with `git ls-remote`. Which nightly is newest stays the installer's own choice, tested offline by `install/test_newest_nightly.py`.

`install.ps1` already told a refused request apart, and is unchanged.

**Tested.**

- `install/test_newest_nightly.py` gains two tests that run the whole installer with a stand-in `curl`. One refuses the request: the person is told the API did not answer, with curl's exit code, and not that there is no nightly. The other answers with a list holding no nightly. Both check that the line to paste arrives. Both failed before the fix and pass after, on this Mac.
- The `gh api` query in the smoke job, run here, gives `nightly-2026-12-21-b52b549`.

**Not tested.** The smoke job itself runs on `main` after the merge, not on this pull request.
