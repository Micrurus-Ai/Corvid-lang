# Unsafe blocks in actions and refinements say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code that reads a built server's action input, and in the code that stops a value outside its `where` rule, now says why it is sound. The compiler's lint holds both files to that.
