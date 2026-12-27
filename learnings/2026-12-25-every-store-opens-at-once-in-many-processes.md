# Every store opens at once in many processes

On a built server each request runs in a process of its own. So the first requests after a start, or after an upgrade, can open the same store at the same moment. Before, one of them could fail and answer `500`: the same request sent twice at once to a route that waits for approval did this.

Every SQLite store Corvid keeps (held requests, activity, the approval queue, kept tokens, the durable queue and kept values) is now set up by one process at a time. Each process waits up to five seconds for another to finish. A store written by an earlier release gains its newer columns the same way.

A durable queue written before jobs had idempotency keys could not be opened at all. It now opens and gains the column.
