# 2026-12-06: a typed stream estimates tokens like a text stream

When a model's provider reports no token count, `with max_tokens` on a streamed prompt is checked against an estimate: four characters to a token, at least one for any text. A stream of typed items (`Stream<Review>`) used to round that estimate up, a text stream down. Both now round down, so a typed stream's estimate can be one token lower than before.

Nothing changes when the provider reports tokens, which every hosted provider does on a stream's last chunk.
