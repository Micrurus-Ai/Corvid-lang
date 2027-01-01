# An option comes with its type

## Fixed

- **Naming an option or a case in a `use` list, as in `use Fail, Down`, is told what to write** (`E0348`): `Down` comes with `Fail`. It was told that `Down` is private and that this file declares it too, and neither was true. The program did not compile before and does not now.
