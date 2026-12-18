# A library built from Corvid can use your tables

2026-12-18

A library built with `corvid build --target=cdylib` now reads and writes table rows, with each conflict, as the same program does under `corvid run`. A host program calls it through the C interface or the generated bindings.

When a call cannot reach its table, for example because the database was not migrated yet, the call returns the `RuntimeError` status with the same words `corvid run` prints. Your host keeps running, and the next call works once the table is there.

Every way of building a Corvid program now runs table operations: a program, a server, a job runner and a library.
