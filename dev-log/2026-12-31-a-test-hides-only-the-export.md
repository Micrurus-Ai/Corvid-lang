# A test hides only the export it means to hide

Readiness 792. pc reported that on Windows, `a_library_without_its_declaring_function_refuses_its_first_call_by_name` got the answer `2` where it expected the refusal, on `main` too.

## Cause

pc measured it on a Windows machine: the built `.dll` holds `\0corvid_library_declare\0` twice. One copy is the name in the export directory. The other is the Rust constant the runtime looks the function up by, which happened to sit between zero bytes in `.rdata`. The test renamed every match, so the runtime looked for `corvid_library_declarX`, found the renamed export, and ran. With only the export renamed, the library refuses its first call by name, as #1604 meant. So Corvid was right and the test was wrong.

## What changed

`hide_export` now reads the format's own table:
- Windows: the export directory (the first data directory of the PE optional header), mapped to the file through the section table, and the names its name table points at.
- ELF: the string table linked from the dynamic symbol section.
- macOS: the export trie, as before.

Both tests now assert exactly one entry changed, so a second copy is never renamed again unnoticed.

## Tested

On macOS: the test file's 3 tests pass. The macOS path is unchanged in substance.

Measured on Windows 11 by pc, at 178d3a608: `cargo test --locked -p corvid-driver --test a_library_without_its_declarations_is_refused`, 3 passed, one run, including the test that failed there before.

## Not tested

- The ELF path was not run here; Linux runs it in CI. No CI job runs this file on Windows; that leg is part of 794.
