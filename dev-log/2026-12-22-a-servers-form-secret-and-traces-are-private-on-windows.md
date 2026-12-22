# A server's form secret and traces are private on Windows too

Readiness item 276 (#1152), filed by 202a.

**What was wrong.** `sign_in::context::kept_csrf_secret` created the CSRF secret's file with `0600` on Unix and with whatever its folder's access list gave on Windows. `trace_directory`'s own `private_dir` made the traces directory `0700` on Unix and only created it on Windows. On a Windows server another user of the machine could read the secret that signs every form, and the traces, which hold what people sent.

**What.**

- **One private directory.** The Unix and Windows code that made held uploads' directory private moved out of `held_upload.rs` into `private_dir.rs` (`private_dir::make(dir, kept)`), and `held_upload_windows.rs` became `private_windows.rs`, the access-list code behind both `private_dir` and `private_file`. This is a move of its own commit, with no change in behaviour. `held_upload` and `trace_directory` now open their directories through `private_dir::make`, so the traces directory gets on Windows what held uploads already had: it must be owned by the server's user, and it gets a protected access list for that user alone, which every file inside inherits. On Windows the list is now checked with `others_can_read` once set. `trace_directory`'s own copy is gone.
- **The traces directory follows the held-upload rule on Unix too.** A traces location owned by another user, or one that is a symbolic link, is now refused; before, it was only made `0700`. The upload rule refused both, and one rule for both is the point.
- **The CSRF secret is written through `private_file`.** `private_file::write_private_new` is new: it writes privately as `write_private` does, then links the file into place, which never replaces a file already there. So two servers that start at once on one data directory still agree on one secret, as the old `create_new` did, and neither can read the other's half-written file, which the old code allowed.
- **A kept secret others can read is refused.** Decided: refuse, not rewrite it private. The secret was readable, so it may already have been read; only a new secret ends that. The precedent is `corvid act --token-file`, which refuses a token file others can read, as SSH refuses a key file. The sentence says to delete the file and start again, and that pages already open need a reload. An empty file is still refused first as empty.

**Weakness found and filed.** 279: a built server told to keep nothing (`CORVID_SERVE_STATE=memory`) makes its directory for this run's sign-ins in the system temporary directory with `0700` on Unix and no access list on Windows (`keep_state` in the generated server, `crates/corvid-driver/src/build/server_render.rs`). The generated server does not link `corvid_runtime`, so it cannot call `private_dir::make` as it is.

**Tested, in WSL (Linux).**

- `cargo test -p corvid-runtime --lib -- private_file private_dir held_upload trace_directory kept_secret_tests`: 22 passed. New: `private_dir`'s four tests (a new directory is not readable by others; an existing `0755` one is made private; a file in its place and a link are refused), `trace_directory`'s `a_new_traces_directory_is_readable_by_its_owner_only`, `private_file`'s `a_new_private_file_is_written_once_and_never_replaces_one`, and `kept_secret_tests`' `a_new_csrf_secret_is_readable_by_the_servers_user_only` and `a_csrf_secret_others_can_read_is_refused_with_the_fix`.
- `cargo check -p corvid-runtime --tests --target x86_64-pc-windows-gnu` passes, so the Windows code compiles. The C file the crate builds needs `CFLAGS_x86_64_pc_windows_gnu=-D_UCRT` with this machine's MinGW; that is the cross-compiler's headers, not this change.
- `cargo check --workspace --tests` passes.
- `corvid-cli` tests that start `corvid serve`: `serve_request_traces` (6 passed) and `serve_uploads_on_disk` (3 passed). `serve_actions`' `a_restart_keeps_the_csrf_secret_a_signed_in_person_writes_with` wrote its secret with `std::fs::write`, so with the default mode the server now refused it, naming the fix; it writes the secret with `write_private` now, as a server would have. Then `serve_actions` 25 passed, `serve_dev_sign_in` 9, `a_public_page_knows_who_is_signed_in` 5, `signed_out_browser_goes_to_sign_in` 4 and `serve_smoke` 35.
- The tests that build a server binary were not run here (this machine's shared build directory); CI runs them.

**Not tested.**

- The Windows access lists did not run here. CI's Windows job now also runs the `private_windows`, `private_dir`, `trace_directory` and `kept_secret_tests` tests; the new tests check with `others_can_read` on whichever system they run. On Unix the old code already made the file `0600` and the directory `0700`, so the new Unix tests pass before the fix too; the case that fails before the fix is the Windows job's, as with 202a.
- The refusal of a readable secret ran on Linux only here; on Windows the same test gives the file an access list everyone may read (`private_windows::let_everyone_read`), and runs in CI's Windows job.
