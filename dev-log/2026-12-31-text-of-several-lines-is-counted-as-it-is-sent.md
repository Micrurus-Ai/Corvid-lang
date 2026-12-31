# Text of several lines is counted as its form sends it

Found in the review of #1571.

## What was wrong

`form-checks.js` counted every line end as the two characters a browser sends. A form the page script sends itself has one. A valid text was then refused in the browser and never reached the server.

## Decisions

- **The check asks the script that sends.** `action-forms.js` tells `form-checks.js` whether it sends a form itself, by the same conditions its `submit` listener uses.
- **What is sent stays as it is.** Making the script send two characters, as a browser does, would give one text for one field, but a program would then store other text than it does today, and `split("\n")` would leave a `\r` on each line. That is a change of meaning, and is asked of the owner as readiness item 1203.
- **When it is not certain, the check lets the text through.** A live connection can close between the check and the send; the browser then sends the form, and the server refuses a text that is one character too long, in the rule's words.
- **The project board's script is left out.** It sends forms itself too, and its forms are buttons with no box to check.

## Tested

On Windows, in Chrome, on `corvid serve` and on a built server: `scripts/verify_a_generated_form_carries_its_rules.py` with two new cases, a form in a region and a form on a page with a live connection. In each, 199 letters and a line end are let through and accepted, and 201 characters are held back. The old scripts refused the first in a trial on a page of their own. The project board's check, the check of the rules' words and the runtime's own tests pass. The live connection in this check is a stand-in that sends the form as the page script does. `verify --corpus` and the launch check pass. The three other fixes of the same day were in the tree with it.

## Not tested

Firefox and Safari.
