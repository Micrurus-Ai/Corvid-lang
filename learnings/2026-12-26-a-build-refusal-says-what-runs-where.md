# A build refusal names the module and what runs it

`corvid build` refuses a program that calls a standard function native code does not run yet, and now says which module it comes from and what runs it:

```corvid
import "std:io" use io_read_text

agent main() -> String:
    return match io_read_text("notes.txt"):
        Ok(file) -> file.contents
        Err(reason) -> reason
```

```
program calls `io_read_text` from std:io, which runs on the interpreter only - `corvid run` and `corvid serve` run it; a built program cannot read or write files yet
```

Before, the build told you to pass `--with-tools-lib`, which cannot help: `std:io` is built into Corvid.

The modules a build refuses today are `std:io`, `std:db`, `std:json`, `std:path`, `std:cache`, `std:rag` and `std:browser`. Where there is a native way to the same end, the message names it:

- `std:db` (`db_open`, `db_query`, ...): a declared `table` reads and writes SQLite and PostgreSQL in a built program.
- `std:json` (`json_parse`, `json_get_*`): `T.from_json(text)` reads JSON into a declared type and builds. A record's `to_json()` replaces the JSON builder.

The refusal names the call, even when the program matches on what it answers. Before, a `match` on `db_open`'s answer was refused as "a `match` on `Result<DbHandle, String>`, a value native code does not lay out yet".

What a build did with `std:time`, `std:random`, `std:uuid`, `std:secrets`, `std:crypto` and `std:mcp` is unchanged.

`corvid build --target=<unknown>` now lists exactly the targets the build takes, with its default: `native` (default), `jobs`, `server`, `web`, `wasm`, `cdylib`, `staticlib`.
