# Every unsafe block in the runtime's native bridge says why it is sound

Nothing a program does changes. Every `unsafe` block in the runtime's native bridge, the code a built program calls into, now says why it is sound. The lint that holds this is set once for the whole bridge, so code added to it later is held to it too.
