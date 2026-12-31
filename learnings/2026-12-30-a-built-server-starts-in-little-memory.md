# A built server starts in little memory

A built server checks its handlers file at each start without holding it in memory, so a small container can start it, and its first start after a build is not slow. If a start does take long, the log says which step it is on.
