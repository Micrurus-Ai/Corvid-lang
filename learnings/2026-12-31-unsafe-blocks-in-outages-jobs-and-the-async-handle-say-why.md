# Unsafe blocks in outages, job runners and runtime setup say why they are sound

Nothing a program does changes. Every `unsafe` block in how a built program holds or stops on a failure, in a compiled job runner's calls, and in the runtime's setup now says why it is sound, and the compiler's lint holds each file to that. The three stops that read where they happened are now `unsafe` functions that say what that place must be.
