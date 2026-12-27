# A built program says when a fallback answered a question nobody recorded

When a project answers from recorded answers and a prompt meets a question nobody recorded, a `try ... else` around it answers instead:

```corvid-fragment
agent label(message: String) -> String:
    return try name(triage(message)) else "not triaged yet"
```

Corvid then writes, on standard error, that a fallback answered, the question it asked, and the line to add to `answers/`. This now happens everywhere the program runs: `corvid run` on either engine, `corvid serve`, a program built with `corvid build`, and a built server's log. Before, a program running as native code said nothing, so a built server stored the fallback's answer and nobody was told what to add.

A question that a retry then answered is not mentioned. A question retried and then answered by the fallback is mentioned once.

A built server names the copy of `answers/` that the build put beside it in `target/bin`, because that is the file it reads.
