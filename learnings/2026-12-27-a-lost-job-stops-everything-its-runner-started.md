# A lost job stops everything its runner started

When `corvid jobs run` runs a program's built job runner and the worker loses that job's lease, the job is now another worker's, so the run is stopped. Before, only the job runner itself was killed: a process it had started, such as a tool's command or a Python host, went on working on a job someone else now held.

Now, on Linux and macOS, each job runner starts in a process group of its own, and a lost lease kills the whole group. Nothing the runner started outlives the lease.

- **Ctrl-C** at `corvid jobs run` still asks the workers to finish the jobs they hold and stop. A job runner no longer receives the Ctrl-C itself, so its job is finished as it is on the interpreter, not cut off part way.
- **On Windows** a lost lease still kills the job runner alone. Stopping what it started there is planned.
- **A worker stopped from outside** (`kill`, a closed terminal) does not yet stop its job runner, which runs its job to the end while another worker may take it up. This is planned too.
