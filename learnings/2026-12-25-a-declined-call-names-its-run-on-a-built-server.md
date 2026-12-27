# A declined call names its run on a built server

On a built server, declining an assistant's held call, confirming it too late, making a grant and revoking one are each now a run of their own. Each run starts with the request that was made, then says what happened, and the answer names that run in `Corvid-Run`, as under `corvid serve`. So the trace of a program shows who ended a call and why, on both servers.
