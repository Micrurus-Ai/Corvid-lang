# Unsafe blocks in JSON builders, responses and number methods say why they are sound

Nothing a program does changes. Every `unsafe` block behind a native `JsonBuilder`, `response.header(name)` and the number methods a built program calls into the runtime for now says why it is sound, and the compiler's lint holds each file to that. The number methods' exports that read a stop place are now `unsafe` functions that say what the place must be.
