# A server's form secret and traces are private on Windows too

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A server with a data directory and no `CORVID_CSRF_SECRET` keeps the secret that signs its forms in `csrf-secret` in that directory, and a program with a `traces:` block keeps its traces in the directory the block names. Both `corvid serve` and a built server keep them this way.

- **On Windows**, the secret's file and the traces directory now get an access list that lets the server's own user alone read them, and the traces inside inherit it. Before, they had whatever their folder's access list gave. On Unix they were already `0600` and `0700`, and still are.
- **A kept secret others can read is refused.** At start, a `csrf-secret` file that another user of the machine can read stops the server:

  ```text
  the CSRF secret at state/csrf-secret can be read by other users of this computer, so any of them could make a form this server accepts; delete the file and start the server again: it makes a new secret only the server's user can read, and pages already open need a reload
  ```

  The secret may already have been read, so the server does not quietly make the file private and keep using it.
- **A traces location follows the rule upload directories already follow.** A traces location owned by another user, or one that is a symbolic link, is refused at start, naming it. Before, it was made `0700` on Unix and used.

## Who is affected

- A Windows server whose `csrf-secret` was written by an earlier release, in a folder whose access list lets other users read it: its next start is refused with the sentence above. Delete the file and start again. A secret set with `CORVID_CSRF_SECRET` is not affected.
- On Unix, a `csrf-secret` someone made readable with `chmod`, or one copied in with the default mode: the same.
- A program whose `traces:` location is a symbolic link: name the directory it points to.
