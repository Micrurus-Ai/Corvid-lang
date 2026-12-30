# A migration is planned in a schema of its own

On PostgreSQL, `corvid migrate plan --in-its-own-schema` plans the next migration in your own database. You no longer need a second, empty one. The plan works inside a schema it creates, in a transaction it rolls back, so nothing it made is left behind. It refuses a migration that would reach anything outside that schema, and says what to do instead. If your role may not create a schema, make an empty one and name it with `--in-schema NAME`. `--scratch` still plans against an empty database.
