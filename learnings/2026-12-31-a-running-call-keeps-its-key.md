# A call that still runs keeps its retry key

A call sent with an `Idempotency-Key` now keeps its key for as long as it runs, on `corvid serve` and on a built server. Before, the key was free ten minutes after the call arrived. So a call that ran longer, under a request time limit over ten minutes, could be started a second time by its retry, beside the first. A call that stopped without an answer still frees its key once it has been silent for ten minutes, as the action-runs reference now says.
