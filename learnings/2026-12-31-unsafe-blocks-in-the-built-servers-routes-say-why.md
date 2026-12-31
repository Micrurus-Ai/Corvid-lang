# Unsafe blocks in the built server's routes say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code that reads a built server's request into a handler's `path`, `query`, `body` and `actor`, and writes its answer or stream, now says why it is sound. The compiler's lint holds the file to that.
