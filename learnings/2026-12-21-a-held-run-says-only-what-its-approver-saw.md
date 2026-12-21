# A built server no longer says an approval failed when a request waits for its next step

A request with two `approve` statements waits for a reviewer at each one. On a built server, the run that decides the first step used to write "approval `SendMoney` failed: approval queued for review" when it reached the second, though nothing had failed. It now says nothing there, as `corvid serve` does. The request waits for its next step as before.
