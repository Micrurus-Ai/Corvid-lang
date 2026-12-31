# Text of several lines is counted as its form sends it

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

A box of several lines with a length rule could refuse a text the server accepts. A browser sends a line end as two characters, and Corvid's page script sends it as one. The form's own check always counted two. So in a form the script sends, one in a result region or on a page with a live connection, 199 letters and a new line were refused by `len_between(0, 200)` before they were sent.

The check now counts a line end as that form will send it. What any form sends is unchanged.
