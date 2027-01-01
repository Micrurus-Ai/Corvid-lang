# Building while the last build still runs

On Linux and macOS `corvid build` may run beside the server it built before: that one keeps running as it was until you restart it. On Windows a running program's file cannot be replaced, so the build waits up to ten seconds for it to end and then names the program to stop.
