# Apply migrations before starting a worker

If a table or column is missing, `corvid jobs run` and `corvid schedule run`
name it before taking work. Run `corvid migrate plan`, review the migration,
run `corvid migrate up`, then restart the worker.
