# A built server decides its headers by one rule

A built server now decides, for every answer, whether a cache may keep it and whether it is compressed, by one rule that `corvid serve` will share.

- An answer the program gives to someone signed in (a session cookie, a bearer token or an assistant's grant) is sent with `Cache-Control: private, no-store`, so no browser or proxy keeps it, and it is never compressed. A header the program sets itself wins.
- An asset, the page script, Corvid's look and the icon are the same for everyone. They keep their own cache rule and are compressed when the browser asks, whoever is signed in.
- Connections stay open between requests.
- A `POST` to an asset is refused `405` with the same JSON body as any other `405`.

`corvid serve` does not follow this rule yet. Until it does, the two servers can still send different headers for the same answer.
