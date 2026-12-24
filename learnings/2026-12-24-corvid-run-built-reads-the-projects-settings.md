# `corvid run` reads your project's settings on every tier

`corvid run` builds a program to native code when it can, and now that built run reads the project's `corvid.toml`, as the interpreter does. Before, it read none: a call to an MCP server declared under `[mcp.servers]` answered "MCP server `<name>` is not configured", and the project's model catalog was not seen, though the same program worked with `--target interpreter`.

If you set `CORVID_CONFIG` yourself, `corvid run` uses the file you named.
