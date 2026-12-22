# A built server that keeps nothing keeps it private on Windows too

A built server started with `CORVID_SERVE_STATE=memory` keeps this run's sign-ins, approvals and CSRF secret in a directory of its own. That directory is now private to the server's user on Windows as well as on Unix: only that user can read it (an administrator aside), and everything made inside inherits that. If the server cannot make the directory private, it refuses to start and says why. It does not run with a directory other users can read.
