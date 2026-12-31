# Tests that depended on the moment they ran

- **The day's record of refused deliveries.** A server keeps one file for each UTC day. The tests of it expect one file, and a run on #1675 went across midnight and had two, as it should. They now wait for the next day when this one has two minutes or less left.
- **The sweep of old approval records.** The test wrote a record and at once asked for every record older than now to be removed. Written and swept in the same millisecond, the record was not older, and the test failed once in a busy run. It now gives the record an age of two hours and calls the sweep a server calls, with its hour of grace. The test beside it, of the files kept for a request, had the same weakness and is written the same way now.

Neither fault was in what a server does.

## Tested

On Linux: the runtime's `held_requests` tests, and both test files of refused deliveries on `corvid serve` and a built server. When to wait is tested with fixed times.

## Not tested

A run across midnight itself. Windows and macOS.
