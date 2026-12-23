# A native refusal names the file it is in

When a program cannot be built as native code yet, `corvid build` and `corvid run --target native` say why and where. In a program of several files, "where" now includes the file:

```
`main.cor` cannot be built as native code yet: program calls `confidence` on `String`,
which native code does not run yet (in `sure_of`, lib/helpers.cor line 5)
```

The file is given relative to the program's folder, and `corvid build` underlines the expression in that file. A refusal in the program's own file gives its line, as it did for a program of one file. A refusal in an agent's `match` arm names the agent you wrote.

Still to come: a refusal of a declaration outside an agent's body (a type's field, a tool or a prompt) in a program of several files gives no line yet.
