# The shared uploads folder names no user

**What was weak.** A server with no data directory holds large uploads under the system's temporary directory, in a folder named for its user so users never share one: `corvid-uploads-1000` (the user id) on Unix, `corvid-uploads-<USERNAME>` on Windows. That path can appear in a start-up error the server logs, so a log said which account the server runs as. CodeQL raised it as a high alert, "cleartext logging of sensitive information", on #1154, where the code moved.

**What.** The folder is named for the first 16 hex digits of the SHA-256 of the user id or name: still one folder per user, and the same one each start, but the name no longer says who the user is.

**Tested.** `held_upload` and the new `the_shared_uploads_directory_is_named_without_the_user` in `corvid-runtime`, 5 passed on Linux (WSL). The new test holds that the name is not `corvid-uploads-<user>`, which is what the old code wrote, that it is the same for one user, and that two users get two names.

**Not tested.** Windows: its `USERNAME` branch takes the same `user_tag`, compiled and run only by CI's Windows job. Whether CodeQL closes its alert is seen on the pull request.

**Who sees a change.** A running server's held uploads move to a new folder name after the upgrade; the old folder held only files of runs that have ended, and is not read again.
