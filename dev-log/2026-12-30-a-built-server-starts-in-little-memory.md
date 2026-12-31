# A built server starts in little memory

Readiness 1181. Two testers of the third round saw a built server say nothing for up to 39 seconds on its first start after a build. The next starts took under two seconds. Since #1650 a slow start names the step it is in, and it was "checking that its handlers are the ones it was built with".

A server hashes its route runner at each start, to refuse one that another build replaced. It read the whole file into new memory first. One slow start was caught and sampled every ten seconds. For 75 seconds it was inside that one read, with no time spent in the program itself, and the memory it held grew by about 3 MB a second. The operating system was slow to give out pages; the file itself was already in memory. A large build just before leaves few free pages, which is when this was seen. It was on WSL, as the testers were. Whether theirs had the same cause was not measured.

## What changed

The runner is read a piece at a time, by the server and by the build that records its checksum. The check is the same.

A server no longer needs as much free memory as its handlers are long in order to start. That matters more in a small container, where the start could be refused the memory.

## Tested

On Linux: a test reads from the system the most memory the server ever held, and holds it under half the size of the handlers. On the code before the change the server held 264 MB for handlers of 260 MB, and the test fails. It passes with the change, three times of three, with no slow start among them. It measures memory and not time, so a busy machine cannot make it fail.
