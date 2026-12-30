# A built server keeps an answer past a busy store

A built server that declares `retries answered for:` now keeps a call's answer even when another process holds its store for more than five seconds, as `corvid serve` does. Before, it could lose the answer, and a retry after the call counted as unfinished would run the action a second time.
