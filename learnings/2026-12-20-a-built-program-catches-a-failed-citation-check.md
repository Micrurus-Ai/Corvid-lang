# A built program catches a failed citation check

An answer that quotes nothing from what its prompt `cites ... strictly` is a model failure in a program built with `corvid build`, as it already was under `corvid run` and `corvid serve`. A `try ... else` around the call takes it:

```corvid
reply = try answer(notes) else grounded_echo("the notes do not answer that")
```

Without a `try`, the built program stops saying `citation verification failed for prompt `answer``, as before, but as Corvid's stop, not a crash. The uncited answer never reaches the program.
