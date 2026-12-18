# Check the first line of a rollback

Run `corvid migrate down --dry-run` to see which migration would roll
back. After a successful `corvid migrate down`, the first line names
the migration and database. The fields below still include the SQL
path and whether the history changed. Saving a previous rollback's
history does not undo another migration.
