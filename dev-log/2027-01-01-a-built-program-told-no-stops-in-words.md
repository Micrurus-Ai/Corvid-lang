# A built program told no stops in words

A program with an `approve` asks at the terminal. Answer "no", or run it with nobody there, and the interpreter says `error: approval denied for ...` with the line, and ends with 1. A built program printed a line of its own and then died of an illegal instruction, exit 132, which looks like a broken binary. The work behind the `approve` was never done, on either. An AI tester of the fourth round found it.

The compiled code ran a trap after the runtime came back with a refusal. The runtime now ends the program itself, as it does for every other error, with the interpreter's words and the line of the `approve`, which the compiled code hands it. Ending there also ends the run's trace as a failure. A library still returns the refusal to its host, and a server's held request still tells the server.

**Tested.** On Linux: one program on the interpreter and as a built binary, told "no", with nobody there and told "yes", with the sentence, the place and the exit code compared; several approvals in one request, the work before an approval, and approvals on both servers; a library that calls Python; the runtime's bridge, recorded traces, and the approvals of the engines' parity tests. **Not tested:** Windows and macOS, and the full suite, which CI runs.
