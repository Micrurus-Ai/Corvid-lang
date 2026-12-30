# A streamed answer is counted as a client reads it

The test that a caller who stops reading still gets the whole answer failed on `main`: 59,999 items of 60,000, on the built server.

No item was lost. A built server passes on its runner's output as it reads it, up to 8,192 bytes at a time, and each read is one chunk of the HTTP answer. A chunk may therefore end inside the words `event: chunk`. A client puts the chunks together before it reads the events, so it sees every item. The test searched the raw answer, chunk sizes included, and missed the item whose name was split.

## What changed

- The test takes the chunk sizes out first, with the reader another test already had. That reader is now in the shared test support, and it fails on an answer cut short where it used to stop quietly.
- A new test holds the case itself: an event split between two chunks is not found in the raw answer, and is read whole.

The servers did not change.

**Measured on Linux:** in one run of the whole file, the built server's raw answer held 59,999 whole names and the decoded one 60,000; in three later runs of the test alone, both held 60,000. All 13 tests of the file pass, and the media test that shares the reader.

## The project board's browser check says why it failed

The same day the browser check of the project board failed once, on a step that waits for an assistant's request to appear in the activity panel. It printed only that the request was not there. The cause is not known. Repeated here on that morning's nightly build, the check passed 12 times of 12; on the pull request's own code it failed once in 12, at a nearby step, while builds were loading the machine. One step already printed what the panel and the server held when it failed. Now every step does, for both people's pages, with the time each of their reads was asked for, answered and read whole, so the next failure tells a page that stopped reading from a server that did not answer.
