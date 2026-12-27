# What should we read next?

A member chooses *Dracula* or *Emma*. The club keeps the nomination and a discussion question in SQLite. An assistant can make the same nomination for a signed-in member. Both titles have [recorded answers](answers/discuss.jsonl), so you can run this without a provider account.

## Try it locally

From the repository root, enter the example and prepare its database.

```sh
cd examples/reading_club
corvid migrate plan
corvid migrate up
corvid serve --dev-sign-in
```

Open [local sign-in](http://127.0.0.1:8080/auth/dev), enter a name and choose **member**. Open the [club](http://127.0.0.1:8080/), choose **Dracula** and press **Nominate**. The question asks how the letters change what we believe. Refresh the page to see that the nomination stays.

Development sign-in is for your computer only.

## Build it as a server

The same program builds into a server of its own, which draws the same page and takes the same flag. The build needs Rust, and the first one takes a few minutes.

```sh
corvid build src/main.cor --target server
CORVID_SERVE_STATE=memory CORVID_PORT=8080 ./target/server/main_server --dev-sign-in
```

`CORVID_SERVE_STATE=memory` keeps sign-ins only while the server runs; a built server does not choose that for you. It answers from the copy of `answers/` the build placed in `target/bin/answers/`. [Building and starting a server](../../docs/book/16-building.md#building-and-starting-a-server) explains each setting.

## Follow one nomination

In [the program](src/main.cor), `form_for` builds a form from `Pick`. The `nominate` action requires the member's permission. Its `assistants: allow` line lets an assistant acting for the member nominate a book without asking for a second confirmation.

An assistant uses `tools/list` on `/mcp` to discover `nominate`. In the member's session it can send this `tools/call` request.

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nominate","arguments":{"book":"Emma"}}}
```

The same action asks `discuss` for a question and calls `Nomination.add`. Refresh the page to see the question about matchmaking. The [end-to-end test](../../crates/corvid-cli/tests/reading_club.rs) shows the whole exchange, including the refusal before sign-in. From the repository root you can run it with `cargo test -p corvid-cli --test reading_club`.

To change a discussion question, edit the corresponding answer in the recordings. Keep the question sent to the model unchanged so the recording still matches.
