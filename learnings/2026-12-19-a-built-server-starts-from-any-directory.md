# A built server starts from any directory

A server made with `corvid build --target=server` finds the program's handlers beside itself, where the build put them (`target/server/` and `target/bin/`). It starts from any directory, and the build can name the program by a relative path.

Keep the `server` and `bin` folders together when you deploy. If the handlers are missing, the server refuses to start and names the full path it looked at.
