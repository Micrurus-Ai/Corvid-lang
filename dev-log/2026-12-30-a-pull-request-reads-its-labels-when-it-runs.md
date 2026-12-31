# A pull request reads its labels when its run decides

**What was weak.** The `changed code` workflow decided whether a pull request runs in full from the labels the triggering event carried. `gh pr create --label full-ci` opens the pull request and adds the label about two seconds later, so the "opened" event can carry no label. #1617 was opened that way: its run took the short check, its test legs passed in seconds having run nothing, and its checks read green. #1602, #1607 and #1610 were opened the same way and ran in full, so it depended on timing. Found and reported by the interop session.

**What changed.** The decide step asks GitHub for the pull request's labels when it runs, and uses the event's only when the list cannot be read. It prints the labels it read.

**Tested.** This pull request was opened with `--label full-ci`; its own run's decide log shows the labels it read. Nothing else can test a workflow before it runs.

**Not done, and filed.** A label added after the decide step has run is still missed: adding `labeled` to the triggers would start a run for every label. A test leg that ran nothing still reads as a pass. Both are on the market-readiness list as item 770.
