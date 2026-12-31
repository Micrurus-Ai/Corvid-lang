# A password among connection settings is hidden

A database's address may be written `postgres://app:...@db/orders` or `host=db user=app password=... dbname=orders`. Its password is replaced wherever the runtime writes text, in both forms. A credential in the path of an address, as some webhook addresses hold, is still replaced only when the program reads the address with `secret(...)` or its variable is named like a secret.
