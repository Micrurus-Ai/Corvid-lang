# A built program reads and writes files

`corvid build` now builds a program that reads, writes or lists files with `std:io`. The built program gives the same answers as `corvid run`.

```corvid
import "std:io" use io_read_text, io_write_text

agent main() -> String:
    written = io_write_text("notes/today.txt", "bread at nine")
    return match io_read_text("notes/today.txt"):
        Ok(file) -> file.contents
        Err(why) -> "could not read: " + why
```

```toml
# corvid.toml
[io]
root = "data"
```

A program can touch only files under its `[io] root`. A relative root is read from the folder of the configuration file:

- `corvid run` and `corvid serve` use the project's `corvid.toml`;
- a built program uses the `corvid.toml` beside it, which `corvid build` places there, or the file `CORVID_CONFIG` names.

`CORVID_IO_ROOT` overrides the setting on both engines. When you deploy a built program, put its data under the root, next to its `corvid.toml`.

With no root configured, every file call is an `Err` that names `[io] root`. A path that leaves the root is an `Err` too. A replay serves reads from the recording and writes nothing to disk.
