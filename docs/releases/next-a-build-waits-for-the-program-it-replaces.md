# A build waits for the program it replaces

## Fixed

- **A server built on Windows** no longer ends with a compiler warning about code Corvid wrote.
- **Building again while the program built before still runs.** On Windows the build ended in the linker's words, `LNK1104: cannot open file 'target\bin\main-routes.exe'`, even when the server had just been stopped and only a last request was ending. The build waits up to ten seconds for it, and then says which program to stop. On Linux and macOS a server can be built beside the one that runs, where it ended with "Text file busy".
