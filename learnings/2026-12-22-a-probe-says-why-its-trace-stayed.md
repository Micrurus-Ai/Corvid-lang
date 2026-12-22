# A check that is not a run says why its trace stayed

A built server's start-up checks and readiness probes leave no trace in the traces directory. If the system refuses to remove one, the server's error output now says which file stayed and why: "corvid: the trace of a check that is not a run could not be removed, <path>: <reason>". On Windows the removal is tried again for up to half a second first, since another program may hold a file it has just opened.
