# A library calls Python

**Readiness item 368.** Proposal: `docs/proposals/a-library-calls-python.md`.

## What changed

- `corvid build --target cdylib` builds a program that imports Python. Through the one placement every build uses (`PythonBuild::place_in`), it places the project's Python files, the plugin and the project's `corvid.toml` beside the library, and prints what the machine needs (`PythonNeeds::library_lines`, which shares one body with a program's list).
- A library's `corvid_library_declare` registers its Python calls through the same emitter a program's `main` uses (`emit_register_python_calls`). Its first call's runtime start (`build_embedded_corvid_runtime`) records the library's folder (`crate::library_folder`), installs the calls from beside the library and runs the start check. A refusal answers that call and every later one.
- Which Python a library opens follows the program's order. The runtime builder reads the `corvid.toml` beside the library when the host names no file.
- Inside a library, the plugin is looked for only at `CORVID_PYTHON_PLUGIN` and beside the library. A missing plugin says it is not beside the library and to build again; a program's words are unchanged.
- A host that already runs Python shares it when the library opens the same image (the same `Py_IsInitialized` address), and is refused by name otherwise.
- A static library that imports Python is refused by name (filed as 396).

## Decisions

- Read `[python] library` from the carried `corvid.toml`, not a copy embedded at build time. Embedding would make a second copy of a setting a program reads from its file, and a deployment could not change it without a rebuild.
- Look for the plugin only beside the library. What sits beside a host's executable is not the library's.
- Desktop first asked for a host that runs Python already to be refused. Trying it showed that a host and a library sharing one Python image work, and that a Python 3.12 host with a library opening Python 3.14 beside it answered only by luck. So the rule compares the images instead of refusing every Python host.

## Found and fixed on the way

- The plugin's missing message told a library's host to "reinstall Corvid" and named the host's executable. It now names the library's folder.

## Filed

- 396: a static library cannot call Python.
- 398: a library cannot use a host's Python that is built into the host's executable.

## Tested

- `a_library_calls_python`, 5 tests, passed on macOS:
  - a host in a fresh process, run from another folder, with the project's files removed, gets the interpreter's answer;
  - a missing module refuses the call in `corvid run`'s words;
  - a missing plugin is refused, naming the library's folder;
  - a static library is refused;
  - a `python3` host whose Python is a shared framework shares it and gets the answer.
- I made the Python-host test fail by switching the image check off, then put the check back.
- Also passed: `corvid-runtime`, `corvid-driver` and `corvid-codegen-cl` library tests, `a_python_call_runs_alike_on_both_engines`, `build_cdylib`, `shared_library_catalog`, `a_built_library_follows_its_answers_line`, `host_bindings_integration`.

## Not tested

- A `python3` built with Python inside its executable, which is the Linux case: the test takes its refusal branch there, and only CI on Linux runs it.
- Windows: the image check is Unix only, since every Windows Python loads the one `python3.dll` the plugin links.
- A host whose shared Python differs from the declared one, refused by name: I saw that refusal on this Mac (a 3.12 host, 3.14 declared), but no test holds it, because a machine needs two Pythons for it.
