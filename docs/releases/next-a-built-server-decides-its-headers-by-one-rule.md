# A built server decides its headers by one rule

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

A built server (`corvid build --target=server`) decides the headers of every answer by one rule. `corvid serve` will follow the same rule; until then the two still differ where `corvid serve` is named below.

- **A signed-in person's answer is kept by no cache.** Every answer the program gives to a request that carries a sign-in has `Cache-Control: private, no-store`, unless the program set its own. A sign-in is a session cookie, a bearer token or an assistant's grant. This covers every page, JSON answer, refusal and redirect. Before, only the approvals, delegations, the activity feed and the assistant were marked.
- **A signed-in person's answer is never compressed.** Compressing a page that holds a form's token beside text the person typed would let someone who can see the sizes of encrypted answers read the token (the attack named BREACH).
- **Assets stay cached and compressed for everyone.** An asset, the page script, Corvid's look and the icon are the same bytes for everyone. They keep their own `Cache-Control` and are compressed when asked, signed in or not.
- **Connections stay open.** A built server no longer sends `Connection: close` on its answers, so a client can send its next request on the same connection. The one exception is the last answer of a server started with a set number of requests.
- **A method an asset does not take** is answered `405` with `Allow: GET,HEAD` and the JSON failure body every other `405` carries. Before, the body was empty.

## What to change

This changes what an operator and a proxy read from a built server.

- A proxy or a cache in front of a built server will no longer keep a signed-in person's pages. A setup that relied on caching them must have the program say so in a header of its own.
- A client that read each answer to the end of the connection must read by `Content-Length` or chunks, or send `Connection: close` itself.
- A signed-in person's answers that were compressed are now sent uncompressed.

## What did not change

No answer's status or body changed, except the asset `405`, which gained a body. `corvid serve` answers exactly as before until its half is built.
