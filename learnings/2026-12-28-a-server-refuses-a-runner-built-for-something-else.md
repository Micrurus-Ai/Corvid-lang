# A built server runs only the route runner it was built with

A server built with `corvid build --target server` checks, before it listens, that the route runner beside it is the file it was built with. A runner from a build for tests (`--for-tests`) beside a plain server, or the reverse, is refused, so a test switch the server refuses cannot be honoured by one of its runners:

```
corvid: this server cannot start: the handlers at `target/bin/main-routes` are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server`
```

Build the server and its runner together, with one `corvid build`. The same check is made before every later start of the runner, so one replaced while the server runs is refused too.
