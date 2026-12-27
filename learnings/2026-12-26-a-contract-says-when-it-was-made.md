# A contract says when it was made

An Application Contract's `generated_at` is the time the contract was made from your program's source, in UTC to the second. `corvid serve` makes its contract as it starts, so `GET /.well-known/corvid` answers the server's start time, the same on every request. `corvid contract app` writes the time the command ran.

Set `SOURCE_DATE_EPOCH` and the field is that time instead:

```sh
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) corvid contract app src/main.cor --out contract.json
```

The file is then the same bytes every time it is written from the same source, so a contract kept in the repository only changes when the program does. A value that is not a whole number of seconds is refused by name.

Before, the field read `"unknown"`.
