# What an approved request cost

A request that waits for a reviewer runs again when it is approved. Its entry in the person's activity now adds what that run spent on models to what the request spent before it stopped. So the cost the person reads is what the whole request spent.

A model call made before the `approve` is paid for once. The approved run reuses its answer and is not charged for it again. A request the reviewer denies costs only what it spent before it stopped.

This holds on `corvid serve`. A built server does not yet add the approved run's cost.
