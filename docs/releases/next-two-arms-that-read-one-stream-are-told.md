# Two arms that read one stream are told

## New

- **Two arms of a `parallel:` block that read one stream are a warning** (`W0903`). A stream gives each item once, so the arms share its items and timing decides which arm gets which. The answer may differ from run to run. To give both every item, read the stream into a list before the block.

It is a warning only. Arms meant to share the work of one stream need no change, and the program runs as it did.
