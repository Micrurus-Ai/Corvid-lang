# A library without its declarations is refused

A library built by `corvid build --target cdylib` installs its declarations (model prices, `traces:`, calc rules, tables, model files and Python calls) through a function it exports, `corvid_library_declare`, when its first call starts its runtime. If that function cannot be found, the first call through `corvid_call_agent` is now refused with:

> this library does not export `corvid_library_declare`, the function that installs its declarations, so it would run without its model prices, `traces:`, calc rules, tables and Python calls. Build it again with this release of corvid.

Before, the library ran without those declarations and said nothing. Windows libraries built before #1544 lacked the export.

A host that calls an agent's own exported function, as one that links the library statically does, is not affected: that function installs the declarations first and tells the runtime so.
