# A body too large is answered, not cut off

A built server that is sent a body larger than it reads now answers `413 body_too_large` in a way the client always receives. Before, it answered while the body was still arriving and closed the connection. A client could then fail to send the rest, and on Windows could lose the answer entirely. The server now takes and drops the rest of the body, up to four times its limit and for at most two seconds, before it answers, as `corvid serve` does.
