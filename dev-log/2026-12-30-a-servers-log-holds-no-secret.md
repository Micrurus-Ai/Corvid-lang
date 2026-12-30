# A server's log holds no secret

Readiness 833. A log is read and shared, and an error quotes what it was given: an address, a path, a provider's answer. A built server has replaced the process's secrets in every line since 28 December (item 635). `corvid serve` did so in one line, the one for a failed request. Sixty other lines of its own, and about thirty the runtime writes for either server, printed the error as it was.

## What changed

- The writer the native bridge used, `say!`, is now the runtime's (`corvid_runtime::log_line`), and `corvid serve` writes with it too. It replaces every secret the process knows and the password of any address, by the rule traces use.
- One test in each crate reads the sources and fails when a line is written past it. What is written past it on purpose is data another process reads, each marked by its constant.

## Python's error stream (738)

Python runs inside `corvid serve`'s process, so what it wrote to `sys.stderr` went round the log's writer. The runtime now hands the Python plugin its writer, and `sys.stderr` becomes a standard text stream whose bytes go there. A built server's Python host does the same. Its parent already replaced secrets in each line it relayed, but a key of several lines, such as a signing key, is recognised only whole, and it reached a built server's log line by line.

What Python writes is held until it ends a line, so a key written by one `print` arrives in one piece.

Two other ways were considered:

- **Replace the process's error stream itself with a pipe the server reads.** It would also see a C extension's writes. It loses the last lines when the process crashes, which are the lines a crash is explained by.
- **Do it for every command.** `corvid run` in a terminal leaves Python its terminal, so a progress bar still draws.

The plugin's version goes from 4 to 5. `corvid` and its plugin are installed together, and a plugin of another version is refused by name.

`say!` also no longer panics when nobody reads the log any more. The line is lost, and the request that wrote it goes on.

## What Python prints (found by two of the AI testers, 30 December)

Python keeps what it prints to a pipe or a file until its buffer is full or it shuts down. The plugin never shuts Python down, so a plain `print()` was lost whenever no terminal was looking. The plugin now has Python write each printed line as it ends, and writes what is left when a call is over. In a host program that ran Python first, the output is the host's and is left alone.

The test that said both servers pass on what Python prints used `flush=True`, which is why it never saw this. It prints plainly now.

## A job's stored reason (579)

The worker has replaced secrets before storing a failure's reason since #1407. A record written earlier still holds the reason as it was, and only two of the commands that show one replaced it again. It is now done where the record is read, for the job's reason and its history's, so every command and a server's answer about a waiting job get it, and the two copies are gone.

## Left as it is

- The checker's findings printed before a server starts show the program's own source, as `corvid check` does.
- What Python prints to its standard output reaches either server's output as it is, and so does what a C extension, or a program Python starts, writes to the error stream itself (filed).
- A secret the process has not been told of, and whose variable is not named like one, cannot be recognised (item 835).

## Tested

On Linux. A server whose folder for traces cannot be made quotes the path in its error. With a variable named like a secret inside that path, the old code printed it, and the line now says `<redacted>`. The runtime's library tests, the command line's unit tests, the smoke tests, the failure pages and served traces pass.

For Python: one program writes keys in six ways (`print`, `logging`, the stream's bytes, a traceback, a thread, and a key of several lines), and neither server's log holds one. With `corvid serve`'s connection taken out, its log held all of them. With the built server's taken out, its log held the key of several lines. The other tests of Python under both servers pass.

## Not tested

Windows and macOS here; CI runs them. A live error from a real Postgres or a real provider was not looked at in a log.
