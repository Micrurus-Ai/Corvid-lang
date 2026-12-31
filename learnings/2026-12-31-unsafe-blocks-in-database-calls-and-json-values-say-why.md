# Unsafe blocks in database calls and JSON values say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code behind `std:db`'s calls, a native `JsonValue` and a native database handle now says why it is sound, and the compiler's lint holds each file to that.
