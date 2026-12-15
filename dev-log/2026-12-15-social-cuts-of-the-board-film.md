### Two short cuts of the board film, for a feed

**Why.** The owner wanted a video to post on LinkedIn and Reddit. The film at the top of the README is wide, has no captions and is paced for someone already reading the page. A feed is watched muted, often on a phone, and decided in two seconds; a programming forum wants the technical thing shown plainly.

**What this change does.**
- `scripts/record_board_social.py` films two cuts of the same real session as the README film: `--cut linkedin` (square, about 31 seconds, large captions above the window) and `--cut reddit` (wide, about 22 seconds, one field renamed and the compiler's real output).
- `scripts/record_board_film.py` has the parts both films use taken out into functions (serving the board, opening the stage, the three steps of the rename, the encoding), so the new script calls them and does not copy them. The README film's own check passes unchanged.

**Decisions, each from the owner's review of a draft.**
- *It opens on movement.* The square cut starts on four cards moving, not on a title card. The session still happens in its real order (the goal, then the sentence); the film is assembled with that part first, and each part is shown once.
- *The words are about the language, not the board.* A first draft opened "One sentence. Four cards move.", which read as an advertisement for a task board. It opens "This whole app is written in one language." and then "It's called Corvid."
- *The whole screen, with one zoom to focus.* A first draft was zoomed in and the columns the cards travel to were out of view. The window is shown whole; the camera goes in once, on the composer while the goal is typed, and comes back; it never moves while cards do. The run fails if a board shot is cropped or a line of code passes the window's edge.
- *No note about how it was made,* as on the README film.
- *The Reddit caption says what the compiler really names.* The plan was "The page. The API. The database. The prompt." The real output for that rename names the page and the assistant's steps, so that is what the caption says.
- *The numbers are counted when the film is made,* by the comparison's own script: the lines of the board, and the files and lines of the same feature written the usual way.

**Tested.** Both cuts were filmed whole and their stills read at each stage; the script's own checks passed (each beat did what its caption says, every board shot whole, each part of the session shown once); the README film's `--frames-only` check passes after the change.

**Not tested.** No CI job films these cuts; the README film's check covers the shared machinery. How the square cut reads on a phone was judged from stills: card titles are small there, and the captions carry the message.
