# A built server starts as corvid serve does

**What.** Two more from tester 4's comparison on 0.2.6-beta.3 (readiness item 232). A built server given a `CORVID_SERVE_DATA_DIR` that did not exist refused to start with "failed to open auth db: unable to open database file"; `corvid serve` makes the directory. And a built server whose port was taken said only "Address already in use", where serve says `bind 127.0.0.1:8080: Address already in use`.

**Change.** `corvid_runtime::data_dir::from_environment` makes the directory `CORVID_SERVE_DATA_DIR` names, with those above it, and says which one when it cannot. `corvid serve` calls it, as does every place a built server's handlers read the setting: the sign-in context, the session store, the activity store, the approval queue and the approval wait. There were five copies of reading the setting, and none of them made the directory. The built server names the address it could not bind, in serve's words.

**Measured, not changed.** A relative database `location` is opened from the directory the server is started in, by both servers alike: each makes an empty file there and refuses without naming it. Changing that changes `corvid serve`, so it is filed on the backend roadmap.

**Tested.** `a_data_directory_that_does_not_exist_is_made_by_both_servers` starts each server with a data directory two levels deep that does not exist; each is ready and the directory exists. `a_port_another_program_holds_is_named_by_both_servers` holds a port and starts each server on it; after each server's own prefix, the words are equal and name the address. Both fail before the change and pass after. Three unit tests in `data_dir.rs`. `cargo check --workspace --all-targets`. Not tested: a data directory that cannot be made, beyond the unit test.
