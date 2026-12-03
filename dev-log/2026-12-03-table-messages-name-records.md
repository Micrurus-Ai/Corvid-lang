# 2026-12-03: Table messages name types as the program declares them

The interpreter's table bridge wrote the declared type in seven messages with `Type::display_name()`, which writes a record as `struct`. Examples: "a String where the column holds List<struct>" and "the database holds ... where the declaration says struct". They now use `IrFile::type_name`, which the Mac session added in #211 for the interpreter, native and WebAssembly messages, so a table message names `List<Note>` as the rest do. The Mac session pointed out the lines.
