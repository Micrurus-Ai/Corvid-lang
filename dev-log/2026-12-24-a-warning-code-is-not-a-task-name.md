# A warning code is not read as a task's name

`messages_name_no_internal_tasks::no_reader_page_names_an_internal_task` failed on `main` once #1282 wrote "`corvid check` warns of it (W0103)" in `docs/reference/stdlib/mcp.md`. The check refuses short names like `B09` or `52i` in prose. It already let through `E` followed by four digits, an error a reader can look up, but not `W` followed by four digits, a warning a reader looks up the same way. The page was right and the check was too narrow.

`is_short_task` now lets through `E` or `W` followed by four digits. `short_names_are_refused_in_prose_only` holds `W0103` beside `E0242`.

## Tested

- `messages_name_no_internal_tasks` passes (5) on `main` with #1282's page. On CI before this change, the reader-page test failed on that line.

## Not tested

- Nothing else changes. The check still refuses every other short name.
