# Unsafe blocks in forms and stream fan-out say why they are sound

Nothing a program does changes. Every `unsafe` block in the native code behind `form_for`, `button_for` and `address_for`, and behind a stream's `split_by`, `merge` and `ordered_by("sorted")`, now says why it is sound. The compiler's lint holds each file to that.
