# A table that scrolls shows it

A tester put a long word in a table's first column and did not see that there were more columns (readiness 1189). `ui.table` already draws the table in a region that scrolls and that the keyboard reaches, and its words are kept whole on purpose (756), so what was missing was the sign.

**Decided.** Two shades that stay with the region and two covers that move with the table, all of them backgrounds in `page-look.css`: no script, no new element, nothing for a screen reader to meet. The cover takes the colour behind the table, which is another one in a card and in a dialog. **Considered:** a line of text such as "scroll for more", which is there when the table fits, and breaking long words, which 756 decided against.

**Left of 1189:** the approvals page shows a call's values without names. That goes with 889, the words an author declares for a reviewer.

**Tested.** In Chromium, `scripts/verify_page_look.py`: the edges at the start, the middle and the end of the scroll, on the page, in a card and in a dialog, in light and dark, and a table that fits. The same check on the stylesheet before this finds 18 faults. Two pictures at a phone's width were looked at. **Not tested:** Firefox and Safari, and a real phone.
