# A built server runs only the route runner it was built with

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A server built with `corvid build --target=server` checked, as it started, that its route runner (`target/bin/<name>-routes`) was the file it was built with. It now holds every later start of the runner to the same check:

| The runner beside a running server is | before | now |
| --- | --- | --- |
| Left as it was built | runs | runs |
| Replaced by another build's file | runs, whatever it is | not run: the request is answered `500`, and the log says "this server cannot run its handlers: the handlers at ... are not the ones it was built with, so another build replaced them; build the server again with `corvid build --target server` and start it again" |
| Put back as the file it was built with | runs | runs |

## Why

A runner from another build can disagree with the server on everything it was built with: its routes, its rules, and whether it honours test switches. The check at start was meant to stop that, and held only for the first start.

## Who is affected

A deployment that replaces a built server's route runner without restarting the server. Build the server and its runner together and restart the server, which is what the message says.
