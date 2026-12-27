# A native refusal names a rewritten type as written (readiness 418)

**What changed.** Code generation rewrites each distinct `Response<Body>`, `Conflict<Row>` and `Ranked<Row>` into a record of its own, and the record carries the bare name. Since the check of what native code runs reads the rewritten program (#1453), a refusal said `Map<Response, Int>` where the source wrote `Map<Response<String>, Int>`. Each of the three rewrites now notes which record stands for which written type in a `WrittenTypes`, which `rewrite_types` returns, and the check names every type through it. Naming is recursive, so a rewritten type inside another (`Ranked<Response<String>>`) is named as written too.

**Why this way.** The readiness item asked for a map from record to written type. Putting the written name into the record's own `name` was the other choice; it was not taken because lowering and the runtime read record names, and a record named `Response<String>` would change what they see. The map is kept beside the program, read only by messages.

**Also fixed.** An unneeded `mut` in `python_host::serve`, left by #1455, warned on every build; its own commit removes it.

**Tested.**
- New `a_refusal_names_a_rewritten_type_with_its_arguments` (driver): fails with the old naming, passes now.
- New `a_rewritten_type_inside_another_is_named_as_written` (codegen unit).
- Still pass: codegen lib 79, driver lib 359, `conflict_values` 10, `connector_responses` 4, `diagnostic_type_names` 1, `native_connectors` 10, `ranked_type` 6, `tables_e2e` 6, runtime `python_host` 10.

**Not tested / not covered.** Lowering's own refusals still name a rewritten record by its bare name; none was found that names one today. An `Upload<Format>` becomes one record for every format, so a refusal names it `Upload`, as one type. No answer under `corvid serve` changes; no program's lowering changes.
