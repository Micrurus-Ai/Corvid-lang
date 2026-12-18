For a SQLite program, `corvid migrate up`, `corvid migrate status` and
`corvid serve` tell you when the program declares a change that no
migration holds. If a column's type cannot change exactly, you get the
same reason as `corvid migrate plan` before the server takes a request.
