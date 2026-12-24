# A built server charges the run an approval releases

When a reviewer approves a request that waited at `approve`, the request runs again. A built server (`corvid build --target=server`) now adds what that run spent on models to the request's activity entry, as `corvid serve` does. Before, a built server's entry kept only what the request spent before it stopped, so an action whose model call comes after its `approve` read $0.

What the first run spent is not charged again, because the approved run reuses the calls it already made. A denied request is charged only what its first run spent.
