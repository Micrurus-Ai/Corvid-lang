# Before you build a program that calls Python

`corvid check --native` says whether native code can run the program, and now also when `corvid.toml` does not name the Python a build needs, with the line to add: `library = "found"` under `[python]`.
