# New tokens have a file before they are asked for

## What it is

`corvid connectors oauth rotate --out <file>` asked the provider for a new token pair and only then made the file. A provider may stop taking the old refresh token when it gives a new one. With a path that could not be written, the new pair was lost and the old one could be dead, so a person had to sign in again. The automated review of #1142 found it.

## Decisions

- **The private file is made first, empty, beside the path it is for.** `PrivateFile::beside` makes it and checks who may read it; `put` writes and moves it into place. A check that only asks whether the directory looks writable was not taken: it can say yes where making the file fails.
- **When only the last move fails, the file beside the path is kept and named.** What it holds is whole and private. Removing it would throw away the only copy.
- **On Windows the new file is opened shared with no one.** Its access list is set just after it is made. Another user who opened it between the two could have read what was written later. The same review named this.
- `write_private` and `write_private_new` are now written on the same type.

## Tested

- `a_file_that_cannot_be_written_is_refused_before_the_refresh`: a file in a directory that is not there, and the name of a directory. On the order before this change it fails: the provider was asked.
- Three new tests of the private file: made and never written it leaves nothing; contents that cannot be moved into place stay, private, in the file the error names; on Windows no one else can open it before it is written.
- On Linux: the 16 tests of private files and directories, the 9 of the server's kept secret, and the command's `oauth` tests.

## Not tested

- A real provider: a stand-in gives the new pair.
- A disk that fills after the provider has answered. The error says that the provider gave new tokens and may no longer take the old ones, but the new pair is lost.
- The Windows part, here: the pull request's own Windows job runs the tests of this file.
