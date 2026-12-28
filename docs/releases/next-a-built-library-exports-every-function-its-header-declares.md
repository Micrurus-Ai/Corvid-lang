# A built library exports every function its header declares

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

### On Windows, a library's host can ask why a call failed

The header of a library built with `corvid build --target=cdylib` declares `corvid_last_failure`, which a host calls after any status but OK to read why the call failed. On Windows the library did not export it: loading the function failed with "The specified procedure could not be found". It is exported now, and a test holds that every function the header declares is exported. Linux and macOS were not affected.

**What to do.** Build the library again with this release.
