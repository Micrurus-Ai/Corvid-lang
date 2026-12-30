# A program that needs an index says so

An AI tester added two queries to a program on PostgreSQL on 30 December (readiness 1159). It then refused to start and said that the database had been changed outside its migrations. It had not.

At a start, a SQLite program first replays its migrations in memory, so by the time the stored tables are compared, any difference is a change made by hand. On PostgreSQL that replay needs a scratch database, which a server does not have, so the comparison finds both kinds of difference and cannot tell them apart. The sentence now covers both, with the usual one first.

The routes in the message are named from the program and not by the agent the compiler makes for each. The tables chapter listed three reasons for a refused start and now has the fourth.

**Tested:** the PostgreSQL test of a hand-changed database now also adds a query to the program.
