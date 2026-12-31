# An upload held on disk is not swept while it arrives

## What it is

`held_upload::UploadDir::open` makes a server's folder, then takes the folder's lock. A sweep run by another server between the two saw a folder with no held lock and removed it, with anything written in it. A built server opens a folder in each upload request's runner, so two uploads at once could meet in that gap. A sweep now removes a folder only when its lock is free and the folder has not changed for `SWEEP_AFTER` (one minute).

## Decisions

- **A wait, not a staged name.** Making the folder under a temporary name and renaming it once locked leaves the same question for a staged folder a crash left behind. The wait answers both: a folder being made is microseconds old, and a live server holds its lock.
- **One minute.** A runner that ends without removing its folder leaves its files until the next sweep after the minute; a longer wait would keep large files longer on a busy server.
- **A folder whose age cannot be read is kept.** Removing what cannot be shown to be a gone server's would repeat the fault.

## Tested

On macOS: the new `start_leaves_a_directory_another_server_is_still_making`, which failed before the fix; the updated `start_removes_a_gone_servers_files_but_never_a_running_ones`; the rest of `held_upload`'s tests; `a_large_upload_is_held_on_disk_alike_on_both_servers` (2 tests) on both servers.

## Not tested

- Two built-server uploads racing on a real server; the unit test makes the gap by hand.
- Windows and Linux, until the pull request's run.
