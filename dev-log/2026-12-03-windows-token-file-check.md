# 2026-12-03: A token file other users can read is refused on Windows too

**What changed.** `corvid act --token-file` refused a grant's token file that other users could read only on Unix. On Windows it read any file.
- `corvid_runtime::private_file::others_can_read` is now the one check for both. On Unix it reads the mode bits (any group or other permission). On Windows it reads the file's access list: any read permission (`FILE_READ_DATA`, `GENERIC_READ` or `GENERIC_ALL`) for anyone but the file's owner, this process's user and default owner, `SYSTEM` or Administrators counts.
- Entries that only apply to a folder's children are skipped, and a file with no access list at all is open to everyone.
- The refusal says how to fix it on each system: `chmod 600`, or `icacls ... /inheritance:r /grant:r %USERNAME%:F`.
- The Windows code sits beside the private upload directory's in `held_upload_windows.rs`, which already read the process token and security descriptors.

**Found while testing:** on this build machine the shared `%TEMP%` grants two other accounts read and modify access. A token file written there is readable by another local user, and the check rightly refuses it. So the Windows test sets each access list it checks instead of assuming what a fresh file inherits, and the two integration tests that write a token file lock it down with `icacls` on Windows, as they already did with `chmod` on Unix.

**Tests:**
- `a_file_others_can_read_is_told_apart` (Windows): owner and `SYSTEM` only is private, Everyone with read is not, and Everyone with only `SYNCHRONIZE` is private. It was run on this Windows host and runs in CI's Windows job.
- `a_file_with_group_or_other_permission_is_not_private` (Unix).
