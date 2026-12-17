# A whole number in a `Float` field of a form keeps its point

2026-12-17

A form drawn with `form_for` or `button_for` holds each value as the text the server reads back. A `Float` that is a whole number, such as `2.0`, used to be held as `2`. Now it is held as `2.0`, as Corvid writes a `Float` everywhere else. A person sees the change in the box. Both texts are read back as the same number, so what a form sends is unchanged.

This came with moving the drawing of forms into the runtime, so that a built program can draw the same forms as `corvid serve`. A value's text in a form is now its public JSON written as request text, the exact reverse of how both servers read a form. No other form changed: every other control, label, rule and mark is drawn byte for byte as before.
