# A built job runner checks its tables before it runs a job

2026-12-18

`corvid build --target=jobs` writes a binary that runs one durable job.
`corvid jobs run` starts it for each job, after checking that every
table the program declares is in its database.

The binary now makes that check itself before it reads its job. So it
also runs when you start the binary from a worker of your own. While a
table is missing or lacks a declared column, it stops with the words
`corvid jobs run` uses and its own name, for example:

```
`board-jobs` did not start: table `Note` of database `board` does not exist yet; run `corvid migrate plan` ...
```

It exits with 1, records no outcome and leaves the job in the queue as
it was. Run the migrations it names, then start it again.
