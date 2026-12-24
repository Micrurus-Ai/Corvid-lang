# A built server does what comes before an approval once

A server built with `corvid build --target=server` now behaves as `corvid serve` does when a request waits for one or more approvals. The work a request does before each `approve` is done once. Each approval's run is served what was already done, and does not repeat it. If the program changed so that this work would now be different, approving answers `409 work_before_approval_changed` and the request stays pending.
