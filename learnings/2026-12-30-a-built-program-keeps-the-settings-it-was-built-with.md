# A built program keeps the settings it was built with

A built program remembers the `corvid.toml` it was built with. If the file beside it changes afterwards, as when a second program is built into the same folder, it refuses to start and says the file changed. Before, it ran with the new file's prices and models, so its `@budget` could pass calls it was checked to refuse.

To run a built program with other settings on purpose, name the file with `CORVID_CONFIG=path/to/corvid.toml`. A named file is used as it is. To pick up a changed `corvid.toml`, build the program again.
