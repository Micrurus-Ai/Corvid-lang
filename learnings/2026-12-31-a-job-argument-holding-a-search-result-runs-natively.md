# A job argument holding a search result runs natively

A job whose agent takes an argument holding a search result, such as `found: List<Ranked<Note>>`, now runs in a job runner built with `corvid build`, as it does under `corvid jobs run`. An empty list is read; an item is refused at its place (`found[0]`), because a search result has no JSON form, with the same words on both.

An argument holding a function, a stream, an upload or a page is still refused by a built runner by name, which says to run the job on the interpreter.
