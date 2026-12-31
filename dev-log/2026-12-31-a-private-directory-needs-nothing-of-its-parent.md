# A private directory needs nothing of its parent

## What it is

A server keeps traces and uploads in a directory of its own, and checks that it owns it. It learned its own user by making a file, and made that file in the directory's parent. A directory that was the server's and could be written, under a parent that could not, stopped the server at its start. That is how a container runs with a read-only disk and one volume for traces. The automated review of #1154 found it.

## Decisions

- **The file is made in the directory itself,** which the server has to be able to write in anyway.
- **When it cannot be made there, the directory's mode is set to the owner's alone and it is tried once more.** Only the owner may change a mode, so where that is refused the directory is another user's, and the message says so. The server's own directory, closed to writing, is opened, as one others could read is closed.

## Tested

The tests were run by an ordinary user, as root may write anywhere. A directory under a parent that cannot be written, with the modes `700`, `755` and `555`, is made private and written in; the same test fails on the code before. Another user's directory is refused as such. On the code before, that test fails too, because the refusal spoke of the parent. All 25 tests of the private directories, the uploads and the traces pass.

## Not tested

A container with a read-only disk. The tests take away the right to write in the parent, which is the same refusal by another cause.
