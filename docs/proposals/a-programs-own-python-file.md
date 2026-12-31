# A program imports its own Python file by path

Status: decided and built 2026-12-24. Agreed with the session that owns the front end and the interpreter.

## What is wrong today

A project with its own Python file has to be started with `PYTHONPATH` set by hand. Without it, the first call fails, at run time, with a Python traceback. The guide says so in one sentence; nothing in the program or in `corvid check` does.

## The design

```corvid-fragment
import "./mcp/prices" as prices

import python "./python/crunch" as crunch effects: pure:
    fn summarize(prices: List<Float>) -> Summary
```

A string that starts with `./` or `../` is a file, found from the folder of the Corvid file that names it, as `import "./mcp/prices"` is. `.py` may be left out. Any other string is an installed module, as today. The grammar does not change.

## What it does

- **A missing file is an error at `corvid check`**, at the import, naming the path that was looked for.
- **A path may not leave the project.** The project is the nearest folder above the program's file that has a `corvid.toml`, or the program's own folder when there is none. The check follows links before it compares. `import "./..."` does not check this today; Python files are held to it because they are code that runs outside Corvid's own checks.
- **The file is loaded by its path.** No folder is added to Python's search path, so a project file cannot hide an installed module. Two files both called `crunch.py` in different folders are two modules.
- **What the file itself may import:** installed modules, as usual. `import helper` for a file beside it does not find it, because that would need the search path. The error says to install it as a package or to import it from Corvid. This is a narrowing, and its widening is filed.
- **Traces name the import as the source writes it**, `python:./python/crunch.summarize`. A recording holds no path from the machine that made it, and replays where the file does not exist. Where two imports read alike and are not the same call, each is named by its import too: `python:./helper.total as helper in lib/second.cor`.
- **The effect policy is unchanged.** A file called `os.py` is the project's file, so the rules for Python's own `os` do not apply to it by name.
- **A web bundle and the generated Dockerfile carry the file.** Both find the files the same way.
- **A built program** still refuses `import python` by name.

## How

The path is worked out once, by the driver, after the program is lowered: that is the one place that knows both the file of each import and the project. The interpreter hands it to the runtime, and the plugin loads the file.

## Alternatives considered

- **Add the project folder to Python's search path.** Less to write, but a project's `random.py` would silently replace Python's own for every library in the process.
- **A `[python] path = [...]` setting in `corvid.toml`.** A second place to look, for something the import line can say.
- **`import python "crunch"` tries the project first.** The same line would mean different code depending on what is on the disk.

## Proof

One test program, under `corvid run`, `corvid serve` and `corvid replay`: the call works with no `PYTHONPATH`; two files of the same name do not mix; a missing file and a path out of the project are refused at `corvid check`; the recording replays with the file deleted.
