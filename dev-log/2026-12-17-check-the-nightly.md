# Check the scheduled release when work starts

The two latest scheduled runs failed with the Apple Silicon job cancelled and publication skipped. The reporting job succeeded both times. No open failure issue appeared in the issue list. Added a read-only check for the latest completed scheduled run so a manual build or a run still in progress cannot hide it. The check of the first step failed before the edit and passed afterward against GitHub. No workflow ran on our behalf, no release was attempted and no compiler tests ran for this checklist change.
