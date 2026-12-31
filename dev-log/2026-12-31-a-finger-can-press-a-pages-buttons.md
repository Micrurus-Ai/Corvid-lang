# A finger can press a page's buttons

## What it is

A button in a table row of a generated page was 28 px high, and a field 39 px. An AI tester found "Report lost" hard to press on a phone (891).

## Decision

Where the pointer is a finger (`pointer: coarse`), every button, field and choice is at least 44 px high and wide, the size Apple asks for and more than the 24 px the accessibility guidelines (WCAG 2.2, AA) ask for. With a mouse nothing changes: a table of rows stays as close as it was. The width of the window was not used to tell them apart, since a tablet is wide and a small window on a desk is not touched.

## Tested

In Chromium standing in for a phone, on `corvid serve` and on a built server: the application's page, the development sign-in, a signed-in page and a refused form hold nothing to press under 44 px, and the page does not scroll sideways. On a build without the change the first four fail, with a row's button at 71 by 28. A row's button is still under 40 px high for a mouse. All 142 checks of generated pages pass, and those of the look.

## Not tested

A real phone, Safari and Firefox. The approvals pages under a finger, and three things of the look the check's program does not draw: a form of one field, the box that grows with its button inside, and cards in columns.
