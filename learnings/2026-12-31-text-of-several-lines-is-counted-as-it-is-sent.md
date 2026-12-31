# Text of several lines is counted as its form sends it

A form's own check of a text's length counts a line end as the form will send it: two characters from a browser, one from Corvid's page script. The server counts what it receives, so the check and the server now agree for both. The two kinds of form still send different line ends; `\r\n` or `\n` can reach an action.
