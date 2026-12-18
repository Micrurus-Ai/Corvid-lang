# Small things the testers saw

**Date:** 2026-12-17. Readiness items 156 (#906) and 175 (#907).

## What was wrong, and what was already right

Most of both items had been fixed on `main` by the time this was picked up. Each was checked against `main` before anything was changed:

| Item | What the tester saw | On `main` |
| --- | --- | --- |
| 156 | The start-up list prints the approval addresses for a program with no approvals | Already fixed: printed only when the program has an approval |
| 156 | A generated `<textarea>` carries `pattern` | Already fixed: no `pattern` on a textarea |
| 156 | `GET /auth/session` gives the name and not the roles | Already fixed: roles and permissions are in the answer |
| 156 | The testing chapter says "slice 46h" and "see the known defect below" | Already fixed in the chapter. The grammar reference still said "slice 46h" (and "slice 46a") twice: **fixed here** |
| 156 | The installer's download is 219 MB | Not in this change: install size is the Mac session's |
| 175 | A misspelt field gets no "did you mean" | Field access already suggested one (`b.autor`). A misspelt field in a named literal (`Book { titel: ... }`) did not: **fixed here** |
| 175 | The start-up list marks a route as waiting, not an action | Already fixed: the action carries the marker |
| 175 | The approver's page shows `dev:ana` | Already fixed: the page shows the name the person signed in with, and the id only when no name is known |
| 175 | The install takes 707 MB | Not in this change: install size is the Mac session's |

## What was built

- **A named literal's unknown field names the field it most likely meant.** `struct_literal_check.rs` now calls the checker's one `nearest_name`, the same one field access uses, so `Book { titel: "Dune", ... }` says "`Book` has no field named `titel`; did you mean `title`?". A name close to no field gets no guess, as with field access.
- **The grammar reference says what the `with` modifiers and quality assertions do, with no task codes.**

## Tested

On Ubuntu 24.04 (WSL2):

- `misspelt_fields::a_misspelt_field_in_a_named_literal_names_the_one_it_most_likely_meant` failed with the checker change set aside and passes with it.
- `cargo test -p corvid-types --lib`: 617 pass.
- `cargo test -p corvid-syntax --test grammar_drift`: 3 pass.

Not tested: the already-fixed parts were read in the source and its tests, not walked again in a browser. The checker is shared by the interpreter and `corvid build`, so the message is the same for both; no separate native run was made.
