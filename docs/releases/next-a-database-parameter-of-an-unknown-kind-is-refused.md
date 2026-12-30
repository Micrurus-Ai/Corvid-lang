# A database parameter of an unknown kind is refused

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A `std:db` parameter whose `value_kind` is not `Int`, `Float`, `String`, `Bool` or `Null` is now the call's `Err`.** It was bound as `NULL`, so a misspelled kind, such as `"Text"`, stored a missing value and said nothing. `corvid run`, `corvid serve` and built programs all did so.

**Who is affected:** a program that makes a `DbParam` itself, or binds what `db_param(name, kind, redacted)` returns. `db_param_text(...)`, `db_param_int(...)` and the others like them always set a right kind.

**What to do:** use those constructors. If a call now answers this `Err`, look in the column it wrote for `NULL`s that should be values.
