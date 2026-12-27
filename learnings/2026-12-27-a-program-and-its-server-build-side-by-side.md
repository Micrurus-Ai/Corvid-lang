# A program and its server build side by side

One source can be both a command-line program and a server. `corvid build` writes the program as `target/bin/main`. `corvid build --target server` writes the server as `target/server/main_server`, and its route runner as `target/bin/main-routes`. Building one no longer replaces the other, so both keep working in whichever order you build them.

A built server checks, before it starts, that the route runner beside it is the one it was built with. If something replaced it, the server does not start and says so:

```text
this server cannot start: the handlers at `target/bin/main-routes` are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`
```
