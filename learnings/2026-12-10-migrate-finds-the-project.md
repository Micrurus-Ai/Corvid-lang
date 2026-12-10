# 2026-12-10: `corvid migrate` needs no arguments in a project

Inside a project, these now work as typed:

```sh
corvid migrate plan     # writes the migration your tables need
corvid migrate up       # applies it to the database your program declares
```

`plan` reads `src/main.cor`. `up`, `status` and `down` use the database in your program's `database` block. Before, `plan` needed the file name, and `up` ran against a different default database and reported success while your table stayed missing.

Outside a project, pass the file: `corvid migrate plan main.cor` and `corvid migrate up --program main.cor`.
