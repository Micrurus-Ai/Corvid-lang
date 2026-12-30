# A program that needs an index says so

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**On PostgreSQL, a program that changed since its last migration is no longer told that the database was changed.** Adding a query that needs an index stopped the program from starting with "the database was changed outside its migrations", though nobody had touched it. The refusal now says what is different, and what to do if the program changed and if the database did.

**A route is named as you wrote it** in that refusal and in the comments of a new migration: `GET /brakes`, not `__route__GET___brakes`.
