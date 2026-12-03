# 2026-12-03: Uploads can be held on disk on Windows

**What shipped (widening large uploads held on disk U2; filed 2026-11-27).**
- **Before:** `@upload(..., disk_over_mb: N)` refused to start on Windows, because the server could not prove its directory private. On Unix it is `0700` and owned by the server's user.
- **Now:** `held_upload_windows.rs` states the same rule through Windows security descriptors:
  - **The owner** must be the server: the process token's user, or the token's default owner, which Windows gives everything the process creates. Running elevated, that is the Administrators group, which can read anything anyway. A directory any other user owns refuses to start, as on Unix. CI caught the elevated case: the first version accepted only the user and refused the server's own directory on GitHub's elevated Windows runner.
  - **The access list** is replaced with a protected one, so nothing is inherited from the parent, with a single entry: full control for the server's user, inherited by every file and directory created inside (`D:P(A;OICI;FA;;;<sid>)`). A held file is then readable by that user only, as a `0600` file is.
- **As on Unix,** an administrator can still read anything. The guarantee is that no other ordinary user can.
- **Other platforms:** the refusal stays for any platform that is neither Unix nor Windows.
- **CI:** the Windows job now runs `cargo test -p corvid-runtime --lib held_upload`, so the rule is checked on Windows itself.
- **Tests (Windows):**
  - `the_directory_and_its_files_grant_the_servers_user_only` reads the access list back: protected, one entry, for the server's SID, and a file created inside inherits exactly that entry. Applying it twice is harmless.
  - `a_file_where_the_directory_should_be_is_refused`.

**How it was checked here:** this machine's own Windows Rust toolchain lacks `dlltool`, and the runtime's build script does not cross-compile. So the module was compiled on its own for `x86_64-pc-windows-gnu` in WSL, and its tests were run as a Windows `.exe` on this Windows host. Both passed. CI's Windows job runs them inside the runtime from now on.
