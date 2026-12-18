# The starter board, served by both servers

With a table's totals (#937), and `contains` and `slice` (#952), the board
that `corvid new board` makes builds with `corvid build --target=server`.
A new test, `the_starter_board_serves_from_both_servers.rs`, makes the
board, migrates and seeds it, and copies the project, so each server has
its own database. It signs in the same editor and viewer in each
session store, builds one copy, and sends both servers the same morning:
the board as each person sees it, a card added, a blank title and a
viewer's post refused, the new card taken by each, and moved to Done.

Every answer is the same on both servers: the status, where it sends the
browser, and the whole page. There is one exception. `corvid serve`
attaches `action-forms.js`, the page script that puts the session's token
in each form, and a built server attaches no page script yet. The test
holds that difference by name, and fails when the built server gains the
script, so the pages are then compared whole.

Found: the roadmap said no program reached the missing page scripts,
because only `std:ui` asks for them. The board does, so on a built
server its forms go out with an empty token and are refused. A person
can use the built board only through a program or an assistant. The
item is updated and brought forward as the next step for a built server.

Tested: the new test passes on a branch holding #937 and #952 (about 35
seconds). It is pushed only after both land. Not tested: a browser
driving the built board, which the missing script would stop, and Linux
and Windows, left to CI.
