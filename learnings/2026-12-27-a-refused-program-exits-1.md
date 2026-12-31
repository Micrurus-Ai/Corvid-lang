# `corvid build` exits 1 when it refuses the program

`corvid build` now exits 1 when it refuses the program. That covers a program with no agent to start with, a library that cannot carry its Python yet, and a page script whose route the program already takes. A compile error exits 1 as before. It exits 2 only when it could not do its work, such as a file it cannot read or a flag it does not take. A script can tell "change the program" from "the command could not run" by the status alone.
