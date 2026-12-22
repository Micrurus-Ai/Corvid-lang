# A server's form secret and traces are private on Windows too

A server with a data directory keeps the secret that signs its forms in `csrf-secret` there. That file, and a `traces:` block's directory, are now readable by the server's own user alone on Windows as on Unix: the file and the directory get an access list for that user only, checked once set. Before, on Windows, they had whatever their folder gave, which can let other users of the machine read them.

A server now refuses to start on a kept `csrf-secret` that other users can read, and says to delete it: the server then makes a new one only its user can read, and pages already open need a reload. A traces location that belongs to another user, or is a symbolic link, is refused too, as an upload directory already was. What changed for a working program is in [the release-notes page](../docs/releases/next-a-servers-form-secret-and-traces-are-private-on-windows.md).
