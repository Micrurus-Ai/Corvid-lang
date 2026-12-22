# A collector that cannot be reached is given two seconds to take a connection

A program whose `traces:` block declares `export: otlp(...)` sends each finished run to its collector. A collector is now given two seconds to take a connection, within the ten seconds the whole send may take. Before, a collector that dropped connections held each run for the full ten seconds, and a closed port on Windows was refused only after the system's own retries.

`corvid serve` now sends up to eight runs at once from its queue of 256, instead of one at a time. So when the collector is down, each run is said in the server's log ("could not export the run") within about two seconds of its request's answer, not after every run before it has failed. A built server's runners and a compiled program get the same two-second bound.

Answers are not affected: both servers answer a request before its run is sent.
