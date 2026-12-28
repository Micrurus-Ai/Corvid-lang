# A built server never runs a route runner it was not built with

A server built with `corvid build --target server` checks its route runner before every start of it, not only when the server starts. If the runner beside a running server is replaced by another build's file, requests are answered `500` and the server's log says:

```
this server cannot run its handlers: the handlers at `target/bin/main-routes` are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server` and start it again
```

Putting the file it was built with back makes it answer again. To deploy a new version, build the server and its runner together and restart the server.
