# Count the codes that can offer a fix

The outsider reports describe a misplaced indent, an unfinished line and a role named `agent`. Seven more lexer and parser errors now offer help. A reserved word in a name position gets an example name. An indentation between two blocks gets the two actual columns in spaces.

The generated reference counts each code once if any case can print help. Reading the same diagnostic definitions before and after the change gave 205 of 246 and 212 of 246. This includes warnings. It measures the presence of help, not whether a reader finds it useful.

Both new tests failed first. The wording, coverage floor, regenerated page, driver tests and syntax tests passed on Windows. The full workspace test suite is left to CI.
