# A table in memory is asked for a file

A declared table needs a database that lasts: a SQLite file or PostgreSQL. One in memory is empty each time it is opened, so a program that declares a table there does not start, and says to give the database a file. A test needs none: `corvid test` makes each test's tables itself.
