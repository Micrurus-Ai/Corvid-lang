# A built program reads and writes files

`std:io`'s four tools (`io_read_text`, `io_write_text`, `io_list_dir` and `io_read_image`) run on the interpreter only. `corvid build` refuses a program that calls one, naming the tool and the module. This proposal makes a built program run them with the same result.

## The design in a program

```corvid
import "./std/io" use io_read_text, io_write_text

agent main() -> String:
    written = io_write_text("notes/today.txt", "bread at nine")
    return match io_read_text("notes/today.txt"):
        Ok(file) -> file.contents
        Err(why) -> "could not read: " + why
```

```toml
# corvid.toml
[io]
root = "."
```

`corvid run` prints `bread at nine`. Today `corvid build` refuses the program. After this change, the built binary prints the same line.

## How

1. **The tools go through the runtime, as the time, random, UUID and secret tools do.** `is_native_runtime_tool` names the four std:io tools. Native code then calls them through `corvid_runtime_call`, which runs `Runtime::call_tool`, the interpreter's own dispatch. Path confinement, the refusal of `..` and absolute escapes, a missing file as an `Err` value, and replay (reads served from the recording, writes refused during replay) are therefore one implementation on both engines.
2. **One function decides the root.** Today `corvid-driver`'s `load_io_tool_policy` reads `CORVID_IO_ROOT`, or else `[io] root` from the project's `corvid.toml`, anchored at that file's folder. The rule moves to the runtime as `IoToolPolicy::from_environment_or_config`. The driver and a built program both call it.
3. **A built program's root comes from the configuration it carries.** That is the file `CORVID_CONFIG` names, or the `corvid.toml` that `corvid build` places beside the binary, the same file a built program already reads its MCP servers and `[http] trust` from. A relative root is anchored at that file's folder, as on the interpreter. With no configuration and no `CORVID_IO_ROOT`, every call fails closed with the same message the interpreter gives. A configuration that cannot be read stops the program at start, by name, as it does for MCP servers.

## Alternatives considered

- **Anchor a built program's root at the project folder it was built from.** A deployed binary is moved, and its project folder is not there. The configuration beside the binary is what a deployment controls, and every other setting a built program reads is anchored there. Rejected.
- **Copy the root's files beside the binary.** The root holds the program's data, which may be large and is written at run time. It is the deployer's to place. Rejected.
- **Embed the root in the binary at build time.** It hides a consequential policy, what the program may touch, in the binary where a deployer cannot see or change it. Rejected.
- **Native file code in `corvid-codegen-cl`.** It would be a second copy of the confinement rule, which is a security boundary. Rejected under the single-source rule.

## Three tiers

- **Backend:** a built program and a built server read and write files under the same root, with the same refusals, as `corvid run` and `corvid serve`.
- **Interface:** nothing changes.
- **AI:** an assistant's declared action that reads a file behaves the same in a built server as in `corvid serve`. What the program may touch is still declared in source and configuration only.

## Stability

No program's answer changes on the interpreter. A program `corvid build` refused now builds. `CORVID_IO_ROOT` and `[io] root` keep their meaning.

## Slices

1. One slice, on both engines together: the shared root function, the gate, the carried configuration, and one test that runs the same program on the interpreter and as a built binary. The test covers a read, a write, a listing, a missing file, an escape refused, a program with no root configured, and a replay.

Out of scope: `std:db`'s hand-opened SQLite and `std:json`'s `JsonValue`, which stay refused by name.
