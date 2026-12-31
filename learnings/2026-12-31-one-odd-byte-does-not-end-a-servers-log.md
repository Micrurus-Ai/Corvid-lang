# One odd byte does not end a server's log

What Python, a library it uses or a program it starts writes to the error stream reaches a built server's log, in whatever encoding it is. A byte that is not text is shown as `�`.
