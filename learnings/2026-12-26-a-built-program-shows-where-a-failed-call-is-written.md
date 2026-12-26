# A built program shows where a failed call is written

When a tool, connector, MCP or prompt call fails and nothing in the program catches it, a program built with `corvid build` now shows where the call is written, in the same lines as `corvid run`:

```text
error: tool `http` failed: URL `http://other.example.org/status` is refused: host `other.example.org` is not in this project's `[http] allow` allowlist ([api.example.com]). Add it to the list or change the request URL.
  --> src/main.cor:15:12
   |
15 |     page = fetch(url)
   |            ^^^^^^^^^^
```

- The file is named by its way from the project, `src/main.cor`, on both engines and from whichever folder you run in. A built binary never carries your machine's directories.
- The line shown is your source as it was when the program was compiled, so a file edited since is not shown out of place.
- A failure a library's host reads, or that a `show_each` row marks, keeps its old words.

A streamed prompt, a table read or write, and an atomic block still print their old one-line message in a built program. Their place is the next step.
