# The pages say what a built server does

Five outside testers built an application each and found pages that said a built server could not do what it does, or named a file the build does not write. Each sentence was checked against the code and a run, and the pages now say one thing.

## Building and starting a server

`corvid serve` runs a program's routes and actions from source. `corvid build --target server` builds them into a server of its own:

```sh
corvid build src/main.cor --target server
CORVID_SERVE_STATE=memory CORVID_PORT=8080 ./target/server/main_server --dev-sign-in
```

- The build needs Rust, and the first one takes minutes. The server it makes needs neither Rust nor `corvid`.
- The server is `target/server/<source file's name>_server`. It starts its route runner, under `target/bin/`, for each request.
- A server with signed-in routes or actions does not choose where sign-ins and approvals are kept. Set `CORVID_SERVE_DATA_DIR=<directory>` to keep them, or `CORVID_SERVE_STATE=memory` to keep them only while it runs. With neither it refuses to start and names both.
- A program with an `identity` block needs each provider's `CORVID_OAUTH_<PROVIDER>_CLIENT_ID` and `_CLIENT_SECRET`, or `--dev-sign-in` on your own computer. A built server takes that flag, with the rules `corvid serve` has for it.
- It is not listening the moment it starts: it checks its settings and tables first. It prints `listening: http://127.0.0.1:8080` when it is. A script waits for that line or for `GET /readyz`.
- Start it from the project's directory: a database with a relative `location:` is read from the directory the server is started in.

[Building and starting a server](../docs/book/16-building.md#building-and-starting-a-server) has every setting. A test builds the reading club with these two lines and uses its page.

## Two things a build copies

- **Recorded answers.** A project that says `answers = "recorded"` has its `answers/` folder copied to `target/bin/answers/`, and the built server answers from the copy. An answer added to the project's folder afterwards is used by `corvid serve` at once, and by the built server after the next build, or once the file is copied into `target/bin/answers/`.
- **Python files.** A project's Python files are copied to `target/bin/python/`, with a checksum of each kept in the binary. A built server starts Python once and keeps it, so a module's state lasts between requests, as under `corvid serve`. A file changed after the build stops the next start ("changed after this program was built; build it again"); a server already running keeps the module it imported.

## A plain build of a server program says what to run

`corvid build src/main.cor` on a program with a `server` block and no `main` agent now says:

```text
this program declares a server. Build the server with:
    corvid build src/main.cor --target server
A plain `corvid build` makes a program that starts with an agent named `main`, and this program has none. Its agents: greeting, farewell
```

The list names agents only. It used to hold the program's calcs and actions too.

## A server's pages say their language once

`page language: "en"` in the `server` block is what makes each page say its language. A server whose routes answer pages and that has no such line is warned about (`W0702`), also when each page is drawn with `ui.page_in_language("en", ...)`: the warning is about the server's line, and the checker does not look inside the text a route returns. With the line, `ui.page` is enough. The first application's program now carries the line, and the check that runs the book's programs fails on any warning.
