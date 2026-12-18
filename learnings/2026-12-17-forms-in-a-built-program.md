# A built program draws forms

2026-12-17

`corvid build` used to refuse a program that called `form_for`, `button_for` or `address_for`. Now a built program draws the same forms, buttons and addresses as `corvid run` and `corvid serve`, byte for byte, because both call one drawing in the runtime. An `address_for` given an empty path part stops a built program with the same sentence the interpreter gives.

A built server draws forms on its pages too. When an action refuses what a form sent, a built server now draws the form again holding what was typed, with the sentence that says what to fix under each refused field, exactly as `corvid serve` does.
