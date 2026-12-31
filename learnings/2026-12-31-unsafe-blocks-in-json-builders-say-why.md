# Unsafe blocks in JSON builders say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code behind `json_object_new`, `json_object_set_*` and `json_object_finish` now says why it is sound, and the compiler's lint holds the file to that.
