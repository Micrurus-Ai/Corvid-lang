# Text of several lines is counted as its form sends it

Found in the review of #1571.

## What was wrong

`form-checks.js` counted every line end as the two characters a browser sends. A form the page script sends itself has one. A valid text was then refused in the browser and never reached the server.

## Decisions

- **The check asks the script that sends.** `action-forms.js` tells `form-checks.js` whether it sends a form itself, by the same conditions its `submit` listener uses.
- **What is sent stays as it is.** Making the script send two characters, as a browser does, would give one text for one field, but a program would then store other text than it does today, and `split("\n")` would leave a `\r` on each line. That is a change of meaning, and is asked of the owner as readiness item 1203.
- **Who sends is asked as the form is sent.** A live connection opens and closes while a person writes, and closed, the browser sends the form. The check and the sender ask the connection one question (`takesActions`, which `callIfOpen` asks itself), and each box is checked again when the form's button or Enter is pressed. The first version asked only whether the page had a connection, which a review of the pull request found: with one that was closed, a text that needs three characters was refused for having two. A connection that closes between that check and the send can still be counted wrongly. The server then decides, or the person presses the button again.
- **The project board's script is left out.** It sends forms itself too, and its forms are buttons with no box to check.

## Tested

On Windows, in Chrome, on `corvid serve` and on a built server: `scripts/verify_a_generated_form_carries_its_rules.py` with two new cases, a form in a region and a form on a page with a live connection. In each, 199 letters and a line end are let through and accepted, and 201 characters are held back. The old scripts refused the first in a trial on a page of their own. The project board's check, the check of the rules' words and the runtime's own tests pass. A connection that opens and closes while a form is filled in is held at the least and the greatest length. `sdk/typescript/client/test/live.mjs` holds the connection's answer to what it then does; it was run by hand, since no CI job runs that file. The live connection in the browser check is a stand-in that sends the form as the page script does. `verify --corpus` and the launch check pass. The three other fixes of the same day were in the tree with it.

## Not tested

Firefox and Safari.
