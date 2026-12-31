# Unsafe blocks in typed JSON say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code that turns JSON into native values and back (`T.from_json`, `value.to_json()`, a runtime call's answer, a built server's request and answer) now says why it is sound. The compiler's lint holds the file to that.
