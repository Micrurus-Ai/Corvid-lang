# A date field's calendar button shows focus

2026-12-18

A date field (`ui.date_field`) is reached by Tab in parts: its day, month and year, then its calendar button. While the calendar button had focus, the field lost the look's outline, and only the browser's thin box around the icon showed where focus was. A person using the keyboard could lose their place.

Corvid's look now keeps the field's outline while any part of it has focus, the calendar button included, in light and in dark. Nothing changes in a program.
