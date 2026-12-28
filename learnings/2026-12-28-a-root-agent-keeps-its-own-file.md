# An agent of the root file keeps its own file

When your program and a module it imports both have an agent of one name, an error inside yours is shown in your file, at its own line, under `corvid run` and in a built program alike. Before, the error could be shown with no place, or at a line of the module.

A program with an agent `main` starts with it even when an imported module has a `main` of its own. Before, `corvid run` said the program had no `main`.
