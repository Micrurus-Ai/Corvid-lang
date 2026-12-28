# A stopped worker stops its job

With `[jobs] run = "native"`, each job runs in a process of its own that the worker starts. When the worker was killed, that process used to run the job to the end. Meanwhile the job's claim ran out and another worker ran the job again.

Now a job's process lives no longer than its worker. However the worker ends (killed, crashed, its terminal closed), the job's process stops with everything it started. The next worker to take the job repeats none of the steps that finished, since each is kept in the job's journal. On the interpreter the job always ran inside the worker, so both engines now behave the same.

Not built yet: on Windows, a process the job itself started goes on after the job's process stops.

The reference is [job runners](../docs/reference/cli.md#job-runners).
