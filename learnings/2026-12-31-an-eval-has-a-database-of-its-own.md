# An eval has a database of its own

An `eval` block runs against tables with no rows, made for it alone, under `corvid eval` as under `corvid test`. It never reads or changes the application's data, and needs no migration. An eval that needs rows adds them in its body.
