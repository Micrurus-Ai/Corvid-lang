# An answer is kept for the declared time from when it answered

A server that declares `retries answered for:` keeps each action call's answer for that long, counted from when the call answered. Before, it counted from when the call arrived. So with `retries answered for: 1 minute`, a call that took two minutes answered into a store that already counted it as old, and a retry a second later ran the action again. Now a retry gets the kept answer for the whole declared time after the answer, on `corvid serve` and on a built server alike. Once that time has passed, the key is free.
