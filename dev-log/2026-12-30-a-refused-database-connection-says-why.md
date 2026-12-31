# A refused database connection says why

An AI tester gave a wrong password on 30 December and read "cannot connect to the Postgres database: db error" (readiness 1171). The driver keeps what the server answered, and the cause of a failed connection, beside its own short text, and Corvid printed only the short text.

`connect_failure` now reads both, for the runtime and for `corvid migrate`, which had a copy of the old sentence. The advice about certificates is left out when the server answered, since a certificate was then not the cause.
