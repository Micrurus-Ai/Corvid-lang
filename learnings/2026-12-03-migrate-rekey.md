# 2026-12-03: Finish a key rotation with `corvid migrate rekey`

After rotating a database's data key with `previous:`, deploy the rotated program, then move every row onto the new key:

```sh
corvid migrate rekey app.cor --dry-run   # how many rows are still under the previous key
corvid migrate rekey app.cor             # seal them again under the current key
```

It works in batches (`--batch`, 500 by default) and never overwrites a row someone else saved meanwhile. If it stops part way, run it again. When it says every row of the database is under its current key, remove `previous:` from the `encryption:` line.
