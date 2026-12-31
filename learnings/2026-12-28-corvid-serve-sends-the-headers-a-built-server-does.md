# `corvid serve` sends the headers a built server does

The same request now gets the same headers from `corvid serve` and from a built server. Both decide them by one rule, and a test compares every header of the two servers' answers.

- An answer the program gives to someone signed in (a session cookie, a bearer token or an assistant's grant) is sent with `Cache-Control: private, no-store`, so no browser or proxy keeps it, and it is never compressed. A `Cache-Control` the answer already carries wins.
- An asset, the page script, Corvid's look and the icon are the same for everyone. They keep their own cache rule and are compressed when the browser asks, whoever is signed in.
- Any other answer is compressed when the request's `Accept-Encoding` asks (gzip, deflate, Brotli or Zstandard), except a stream, an image, audio, video, a font or an archive.
- Every answer carries `X-Corvid-Request-Id`. Run `corvid serve --access-log` and each request's line carries the same id as `request_id`, so you can find the line for an answer a client saw.
- A browser's form posted to an action that waits for approval gets the "Sent for approval" page with `Location: /__approvals/<id>`, as the JSON answer has.

The reference lists them under [the headers a server sends](../docs/reference/cli.md#the-headers-a-server-sends).
