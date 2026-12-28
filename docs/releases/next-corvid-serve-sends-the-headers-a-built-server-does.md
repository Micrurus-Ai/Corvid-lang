# `corvid serve` sends the headers a built server does

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

`corvid serve` now decides the headers of every answer by the rule a built server follows ([a built server decides its headers by one rule](next-a-built-server-decides-its-headers-by-one-rule.md)), so the same request gets the same headers from both. Each change below has its own heading because it changes what an operator, a browser and a proxy read.

### A signed-in person's answer is kept by no cache

Every answer the program gives to a request that carries a sign-in has `Cache-Control: private, no-store`, unless the answer already carries a `Cache-Control` of its own. A sign-in is a session cookie, a bearer token or an assistant's grant. This covers every page, JSON answer, refusal and redirect. Before, `corvid serve` marked only a run's answers and the activity feed.

An asset, the page script, Corvid's look and the icon are the same bytes for everyone. They keep their own `Cache-Control`, signed in or not.

### An answer is compressed when the client asks

An answer is compressed when the request's `Accept-Encoding` asks for it (gzip, deflate, Brotli or Zstandard), and it then carries `Content-Encoding`. Every answer that is compressed when asked carries `Vary: accept-encoding`, whether this request asked or not, so a cache keeps the compressed answer and the plain one apart. Before, `corvid serve` never compressed.

Three kinds of answer are never compressed:

- a signed-in person's answer. Compressing a page that holds a form's token beside text the person typed would let someone who can see the sizes of encrypted answers read the token (the attack named BREACH);
- a stream (`text/event-stream`), so each event is sent as it is written;
- an image, audio, video, a font or an archive, which is compressed already.

An answer smaller than 32 bytes is sent as it is.

### Every answer names its request

Every answer carries `X-Corvid-Request-Id`, in the form `req-<moment>-<count>`. The line `corvid serve --access-log` writes for a request has the same id in a new field, `request_id`, so the line for an answer a client saw can be found.

### A form held for approval says where to read it

A browser's form posted to an action that waits for approval is answered `202` with the "Sent for approval" page. That answer now carries `Location`, the address of the approval (`/__approvals/<id>`), as the JSON answer always did, and keeps the other headers the action's answer carried.

## What to change

- A proxy or a cache in front of `corvid serve` will no longer keep a signed-in person's pages. A setup that relied on caching them must have the program set a `Cache-Control` of its own on that answer.
- A client that sends `Accept-Encoding` and reads the body itself must decode it. Browsers, `curl --compressed` and HTTP libraries do this already. A client that does not send `Accept-Encoding` is sent the answer as before.
- A compressed answer has no `Content-Length`; it is sent in chunks.
- A program that reads the access log as JSON finds one more field, `request_id`, on each line.

## What did not change

No answer's status or body changed. A request that sends no `Accept-Encoding` and carries no sign-in gets the headers it got before, with `X-Corvid-Request-Id` and, where the answer can be compressed, `Vary: accept-encoding` besides.
