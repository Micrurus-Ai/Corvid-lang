# A built server reads a run's progress more cheaply

A built server checks who may read a run each time it is read, and every second while a progress stream is open. It used to start a process for each check; it now keeps one for them all. A checked read went from about 10 ms to about 1.4 ms on an Apple M3, so a page with many open progress streams costs the server far less. Nothing a caller sees changes: the same people may read, and a signed-out session is refused at the next check.
