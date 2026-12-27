# A built program can carry its own Python

A program that calls Python can now be built into a folder that runs on a machine with no Python installed. Ask for it in `corvid.toml`:

```toml
[python]
bundle = "3.12.8"
```

`corvid build` fetches that exact standalone CPython (the python-build-standalone build `uv` installs) over HTTPS, checks it against the SHA-256 Corvid pins for it, and unpacks it beside the binary in `target/python-3.12.8/`. Copy the whole `target/` folder and run `bin/main`: the program opens the Python beside it and no other, and reads its standard library from there.

- **Pinned by Corvid.** Each version Corvid offers has its hashes in Corvid's source. Today that is 3.12.8, for Linux and macOS. Another version is refused, listing the ones there are. Windows is refused by name for now.
- **Offline.** With `CORVID_OFFLINE=1`, or no network, download the file the message names and build with `corvid build --python-from <file>`. A file that is not the pinned one is refused.
- **The standard library only, for now.** A program that imports an installed package, such as `numpy`, is refused when it is built, naming the module. Installing your locked packages into the bundle is planned; until then, use `library` for a Python that has the package.
- **`corvid run` keeps your own Python**, where your packages are, and says it is running on the interpreter. `corvid run --target native` runs the built form with its bundle.
- `library` and `bundle` together are refused. A `bundle` line in a project whose program imports no Python is a warning, and nothing is fetched.
- Only Linux x86-64 has been run end to end so far.

See [a built program that carries its own Python](../docs/guides/ffi-python.md#a-built-program-that-carries-its-own-python).
