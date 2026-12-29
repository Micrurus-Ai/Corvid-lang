# A worker on Windows stops everything a job's run started

When a worker running native jobs (`corvid jobs run` with a built job runner) loses a job's lease, the job is another worker's. The worker stops its own run of the job, with every process that run started: a tool, a Python host, anything they started in turn. Unix did this already, by the run's process group. Windows now does too: each run is held in a job object, and the whole object is stopped. Before, on Windows, the run's own process stopped and what it started went on.

A run that ends on its own is unchanged on both systems.
