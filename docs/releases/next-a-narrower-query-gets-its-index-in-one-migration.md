# A narrower query gets its index in one migration

## Fixed

**`corvid migrate plan` makes the new index in the migration that drops the old one,** when a query comes to filter by fewer columns. It wrote only the drop, and the server then refused to start until a second migration was planned.
