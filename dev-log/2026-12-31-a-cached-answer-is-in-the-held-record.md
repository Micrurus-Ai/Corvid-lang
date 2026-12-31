# An answer from the prompt cache is in a held request's record

## What it is

A prompt that is `cacheable: true` can be answered from a cache in the server's memory. A request held for approval keeps a record of each answer it went on from, so that the approval's run is served the same. An answer from the cache was not put in the record. Nothing showed while the server ran, since the approval's run found it in the cache again. After a restart the cache is empty and the record did not hold the answer, so approving was refused as work that had changed, and the request could only be denied and asked again.

Found by reading, in a review of #1250, and shown by a test.

## What changed

- The record is asked before the cache, and an answer the cache gives is put in the record. The run then goes on from what the reviewer was shown, whichever server runs it.
- A durable job's journal is the same code, so a job that runs again on another worker is given the cached answer its first attempt went on from. Before, it asked the model again and could take another path.

An answer from the cache costs nothing and is recorded so.

## Tested

On Linux: the runtime's 1,319 unit tests, one of them new, and `held_record.rs`, `job_journal.rs` and `a_retried_job_repeats_no_paid_call.rs`. The new test holds a request that was answered from the cache and approves it on a second runtime, whose cache is empty and whose model would answer something else: it is served the first answer. On the code before this change it is refused with `WorkBeforeApprovalChanged`, naming the prompt.

## Not tested

- Two real servers with a restart between them: the test stands for them with two runtimes that share a record.
- A durable job with a cached answer.
- Windows and macOS.
