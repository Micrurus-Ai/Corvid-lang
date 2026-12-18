# The starter board builds as a native server

`corvid build --target=server` builds the board `corvid new board` makes,
and the built server answers its pages and actions as `corvid serve`
does. One thing is missing: a built server does not yet attach the page
script that puts the session's token in each form. So on a built server,
use the board's actions from a program or an assistant. A form posted
from its page is refused until that script comes. Use `corvid serve` to
work on the board in a browser.
