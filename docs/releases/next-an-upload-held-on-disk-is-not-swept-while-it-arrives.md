# An upload held on disk is not removed by another server while it arrives

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A large upload held on disk (`disk_over_mb`) could be deleted while it arrived.** Each server keeps held uploads in a folder of its own under the uploads directory, and at start removes the folders whose server is gone, told by a lock the server holds. A server makes its folder and then takes the lock; in between, the folder looked like a gone server's. A built server starts a process for each upload request, so two uploads at the same moment could meet there, and one could remove the folder the other had just made, with the file being written in it. The request then failed reading its file.

A folder is now removed only when its lock is free and it has not changed for a minute. A live server holds its lock for its whole life, so the wait covers only the moment a folder is made.

**What to do:** nothing.

## What did not change

- A server still removes its own folder when it stops.
- A folder left by a server that crashed is removed by the next server that starts a minute or more later, not at once.
