# A web build's error points at the author's file

A `src/main.cor` with a component and no server can be built for the web: the build serves the component as the page at `/`. That page serves people, so the file still says whether their requests are recorded. Without it, `corvid build --target web` now stops at your component and tells you what to add:

```
error: [E0723] error: `src/main.cor` has no server, so the build serves component `ReadingCounter` as a page, and the file does not say whether the requests people send that page are recorded
   ╭─[src/main.cor:3:1]
 3 │ component ReadingCounter:
   │ Help: add `traces: none` as the first line of `src/main.cor` to record nothing, or a `traces:` block with `location:` and `keep:` to record each request
```

```corvid
traces: none

component ReadingCounter:
    state pages_read = 0

    text("Pages read this session: {pages_read}")

    button("Read one page") on click:
        pages_read += 1
```

Before this, the same error pointed at lines 12-14 of `src/main.cor`, lines of the server the build writes, which your file does not have.

No error from a web build points at code the build wrote. One that would is shown at the part of your file it came from: the component for the page server, the `on click:` line for an event handler. None is left out.
