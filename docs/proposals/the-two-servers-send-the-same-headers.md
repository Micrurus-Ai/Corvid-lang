# The two servers send the same headers

**Status:** for readiness item 671. Slice 2, the built server's half, is built. `corvid serve`'s half (slice 3) is not. Mac builds the built server's half; Desktop builds `corvid serve`'s half. No grammar changes. Rule 1 was narrowed on Desktop's review, so an asset stays cached and compressed for a signed-in caller.

## What is wrong

Testers 1, 2, 3 and 4 sent the same requests to a built server and to `corvid serve`. The bodies matched; the headers did not.

| Answer | Built server | `corvid serve` |
| --- | --- | --- |
| A signed-in person's approvals, delegations or assistant answer | `cache-control: private, no-store` | nothing |
| The "Sent for approval" page | `location` to the approval | no `location` |
| Any answer the client asks to be compressed | compressed, with `vary: accept-encoding` | never compressed |
| Every answer | `x-corvid-request-id` | nothing |
| Every answer that ends in `complete` | `connection: close` | keeps the connection open |
| A `POST` to an asset | `405` with no body | `405` with the JSON failure body |

Each difference has a cost:
- A page that must not be kept is kept on one server. On a shared computer, the browser keeps a reviewer's approvals page after they sign out.
- An operator cannot follow a request by its id on one of the two servers.
- `connection: close` makes every client of a built server open a new connection for each request. This costs a TLS handshake per request behind a proxy that does not pool connections.
- A script that reads a `405` finds a body on one server and none on the other.

## The rule for each header

Each rule is decided once, in `corvid_runtime::answer_headers`, and both servers call it. Neither server writes its own copy of any rule.

1. **One person's answer is never kept by a cache.** An answer is private when a handler made it for a signed-in caller. That covers a session cookie, a bearer token or an assistant's grant, on every page, JSON answer, refusal and redirect a handler gives. A private answer carries `cache-control: private, no-store`.

   A static asset or the page script is different. It is the same bytes for everyone and needs no sign-in, so it is not one person's answer. It keeps its own cache policy (`no-cache`) and is compressed under rule 4, whoever asks. A browser sends its session cookie with every request, so making these private would re-send the script and the stylesheet at full size on every page, to exactly the people who use the application most.

   `answer_headers` decides this from a fact the server holds: whether the answer came from the asset and page-script path or from a handler. It does not use a list of routes. An asset that is ever gated by sign-in is private.

   One kind of answer is one caller's without a sign-in: a run receipt, its status read, its progress and its cancel belong to whoever holds the receipt. Both servers send those `private, no-store` whoever asks, because the answer itself says it is a receipt, not because of where it was asked. The approvals, delegations, the feed and the assistant already need a sign-in, so rule 1 covers them; the built server's own marking of them stays as a second guard and never disagrees with the rule.

   An answer to a caller who is not signed in carries no `cache-control`, except where an asset's own policy or the activity feed already sets one. Today the built server marks four kinds of answer private and `corvid serve` marks two. The rule replaces both lists. A list misses the next route; the fact "a handler answered a signed-in caller" cannot miss one. The constant `activity_feed::CACHE_CONTROL` moves to `answer_headers::PRIVATE`, and the old name stays as a re-export.
2. **An answer that starts something to follow says where it is.** A `202` that holds an action for approval carries `location` to the approval's status read, whether the answer is a page or JSON. `corvid serve` already does this for JSON and gains it for the page.
3. **Each answer names its request.** Every answer carries `x-corvid-request-id`, fixed files and the server's own documents included. An answer the program's handler gave holds the same id the server's log line for that request carries. `corvid serve` gains it. The id is a random value. Two servers never give the same id, so a test compares that the header is present and well formed, not its value.
4. **Compression is for answers that are the same for everyone.** Both servers compress an answer when the request's `accept-encoding` asks for it and the answer is not private under rule 1. Such an answer also carries `vary: accept-encoding`. A private answer is never compressed. A signed-in page carries a form's token beside text the person typed, and compressing the two together lets an attacker who can watch the sizes of encrypted answers read the token, one guess at a time (the attack named BREACH). A stream (`text/event-stream`) and an image are never compressed. `answer_headers::compresses(private, content_type)` decides, and `corvid serve` gains compression through the same predicate.
5. **A connection stays open.** Neither server sends `connection: close`, except on the last answer of a built server that stops after a set number of requests (`max_requests`). The built server's `complete` sends it today on every answer, and that stops.
6. **A refusal has the same body everywhere.** A method a path does not take is `405` with the `allow` header and the JSON failure body (`failure_body`), on an asset path as on a route. The built server's asset paths gain the body. `corvid serve` already gives it.

Some differences remain and are meant: `date`, and `content-length` when one answer is compressed and the other is not. Each one is written in the reference beside the headers the servers send, and the comparison helper below names it.

## How it is held

One helper in `serve_support`, `same_headers(built, serve)`, compares two answers' headers. It ignores only the differences that are meant and named above. For `x-corvid-request-id` it checks the form, not the value.

One test, `the_two_servers_send_the_same_headers`, sends the same requests to both servers:
- a public page;
- a signed-in approvals page and its JSON;
- a held action from a page and from JSON;
- a `POST` to an asset;
- an asset fetched by a signed-in caller, with and without `accept-encoding: gzip`;
- a public page and a signed-in page, each asked for with `accept-encoding: gzip`.

It asserts with `same_headers` and fails today on each row of the table.

The tests that already compare the two servers' bodies (`*_alike_on_both_servers`) call `same_headers` as well, one file at a time, as each passes.

## Using all three tiers

- **Backend.** The server already knows, for every request, whether its caller was signed in. So the cache rule follows from a fact it holds, not from a list of routes.
- **Interface.** A page the browser must not keep is never kept, on either server, with nothing written by the developer.
- **AI.** An assistant's answers are one person's. Under rule 1 they are never cached and never compressed, whichever server answers.

## Alternatives considered

- **Neither server compresses.** This is simpler, but every public page and asset would then cost full size on a built server in production. Compressing only what is the same for everyone keeps the saving without the BREACH attack.
- **Mark private answers by a list of routes on both servers.** This is today's way, and it is how the two lists came to differ. Rejected.
- **Leave `x-corvid-request-id` to the built server.** Then a program run under `corvid serve` could not be followed by its request id in the same way, and the comparison test would carry a permanent exception. Rejected.

## Slices

1. This proposal (Mac, 2026-12-28).
2. The built server's half (Mac, 2026-12-29):
   - `corvid_runtime::answer_headers` with rules 1 and 4;
   - the built server sends no `connection: close`;
   - the asset `405` gains its body;
   - compression only through the shared predicate;
   - every answer a handler makes for a signed-in caller is private, and an asset or the page script is not.

   `the_two_servers_send_the_same_headers` lands with `#[ignore]` and the reason "corvid serve's half is not built".
3. `corvid serve`'s half (Desktop, the day slice 2 lands):
   - rules 1 to 4 through the same module;
   - the test un-ignored.

   Item 671 is ticked when this slice is on `main`.

## Stability

These are changes to what an operator and a proxy read, so each one gets its own heading in the release notes, under the rule on changes to what a correct program does (`docs/stability.md`). No answer's body or status changes, except the asset `405`, which gains a body.

## Out of scope

- A declaration that lets a program mark a route's answers as cacheable for everyone, or let a signed-in page be kept. Rule 1 refuses to cache rather than guess. A program that needs a cached signed-in answer is the widening, filed with slice 2.
- Headers a handler sets itself. Both servers already pass those through as written.
