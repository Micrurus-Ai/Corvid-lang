# A decided request says whether it ran

## Fixed

- **A reviewer who comes back to a closed request is told whether it ran.** `409 approval_already_decided` has a new field `ran`, `yes`, `no` or `unknown`, as the request's own address already gives. A request that a server stopped in the middle of deciding was told as "already denied", though it may have run; now it says so, and to check before it is sent again. So does one that ran without needing its approval under a release that had no word for it, and an approved step whose request still waits for another.
