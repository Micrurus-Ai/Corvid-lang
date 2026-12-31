# A private directory needs nothing of its parent

A directory for traces or uploads has to be the server's own and writable. The directory it is in need not be: a server in a container with a read-only disk can keep its traces in a mounted volume.
