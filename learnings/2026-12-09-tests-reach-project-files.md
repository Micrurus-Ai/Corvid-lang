# 2026-12-09: a test can read and write files

```corvid
import "std:io" use io_read_text, io_write_text

agent save(name: String, text: String) -> Result<String, String>:
    written = io_write_text(name, text)?
    loaded = io_read_text(name)?
    return Ok(loaded.contents)

test a_note_is_saved:
    assert save("note.txt", "hello") == Ok("hello")
```

This passed under `corvid run` and failed under `corvid test`, with no file written. It now passes: `corvid test` and `corvid eval` use the project's `corvid.toml` as `corvid run` does, so the file root (`[io] root`), the HTTP allowlist, the embedder and MCP servers are the same in a test as in a run.

- Tests are not sandboxed. A test writes where your program would, under the project's file root. Clean up what a test writes, or write under a directory you ignore.
- A project with no `[io] root` still refuses file calls, in a test as in a run. The call answers an `Err` that says to add `[io]` and `root = "."` to `corvid.toml`.
