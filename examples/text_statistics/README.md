# Text statistics

A small JSON API. Post a text and it is stored with its word count; ask for statistics and the mean and median come from Python's own `statistics` module, called as a typed function. A job runs every minute and stores a rollup.

```sh
corvid migrate plan
corvid migrate up
corvid serve                                  # the API
corvid schedule run --source src/main.cor     # the job, in another terminal
```

```sh
curl -X POST localhost:8080/texts -H 'content-type: application/json' -d '{"body":"one two three"}'
curl localhost:8080/stats
curl localhost:8080/rollups
```

It needs Python installed. It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md), which records what building it found, including why the schedule here says `missed: run once`.
