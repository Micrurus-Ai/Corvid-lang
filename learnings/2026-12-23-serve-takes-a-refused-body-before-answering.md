# A body too large is answered, not cut off, on both servers

A request body over 2 MiB is refused with `413` by `corvid serve` and by a built server. Both now take the rest of the body as it arrives, up to 8 MiB or two seconds, and only then answer, so the client reads the `413`. Before, `corvid serve` closed the connection while the client was still sending: the client saw a failed write, and on Windows the answer could be lost to a connection reset.

A body declared larger than 8 MiB is answered at once by both servers.
