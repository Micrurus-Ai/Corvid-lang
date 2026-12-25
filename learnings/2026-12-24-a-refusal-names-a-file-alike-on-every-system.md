# A refusal names a file the same way on Windows

When `corvid build` refuses something in an imported module, it names the file with `/` on every system, such as `lib/helpers.cor line 5`. On Windows it used to write `lib\helpers.cor`.
