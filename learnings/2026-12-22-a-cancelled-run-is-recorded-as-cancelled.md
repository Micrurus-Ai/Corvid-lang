# A run the person cancelled is recorded as cancelled

Under `corvid serve`, a run that its person cancels with `POST /runs/<run>/cancel` is now `cancelled` in their record of the call at `GET /__activity`, with the reason "the person who started the run stopped it", the same as the run's own state. Before, the record said `failed`, and a durable run cancelled while queued or waiting stayed `pending`. The server's log now says the person stopped the run, where it used to say the run failed because a sibling failed. A built server gives no run receipts yet, so it has no cancel to record.
