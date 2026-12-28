# A caller who leaves a built server's stream is recorded as having left

When the person or agent reading an action's stream closes the connection before it ends, a built server records the call as cancelled, "the caller left before the stream ended", with the items it was sent, as `corvid serve` does. Before this fix a built server now and then recorded such a call as a failed run and wrote a `handler_failed` line to its log.
