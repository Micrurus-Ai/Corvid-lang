# A host's tool is not replaced when a library starts

A host that loads a Corvid library can supply a tool with `corvid_register_tool`, before or after its first call. The host's tool is the one that runs, even when a tool of the same name is built into the library. Before this change, a registration made before the first call was replaced when the library's runtime started.
