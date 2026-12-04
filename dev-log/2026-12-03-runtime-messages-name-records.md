### Runtime and code generator messages name records (2026-12-03)

The roadmap item "Diagnostics name records by their declared names" was half done: the checker names every type through its declarations (`Checker::type_name`, commit 1adbc700), so `corvid check` already said "expected `Card`, got `Note`". The interpreter, native code generation and WebAssembly still called `Type::display_name()`, which cannot see declarations and prints a record as `struct`.

**Now:** `corvid_ir::type_name_among(types, ty)` and `IrFile::type_name(ty)` name a type among the lowered declarations, rendering with the same `Type::display_name_with` the checker uses, so the two tiers cannot name a type differently. Native code generation reaches it as `RuntimeFuncs::type_name`; the WebAssembly import plan carries the declarations.

Converted where a record or sum type can reach the message and a declaration table is in reach:
- interpreter: a grounded agent argument, the type a person is asked for (`corvid ask [Note]`; replay does not compare it, and a record was already read as JSON), `from_json`, connector multipart fields, partial model values;
- native: entry-agent refusals, JSON decode and encode, prompt arguments and replies, grounded attestation, `Result` and `Option` wrappers;
- WebAssembly: agent parameter and return refusals, tool, prompt and approval import refusals.

Left as they are: the extern-C boundary and scalar-only paths, where a record crosses as JSON or is accepted and so never reaches the message; internal "reached lowering" errors; and the interpreter's `tables.rs`, which is in Desktop's table work and is passed to them.

**Proof:** `a_grounded_record_parameter_names_the_record` (interpreter, `Grounded<Note>`), `a_native_refusal_names_a_record_by_its_declared_name` (native, `List<Note>`), `a_refusal_names_a_record_by_its_declared_name` (WebAssembly, an agent parameter and a tool's return), and `a_declared_record_is_named_as_declared` (the IR rule).
