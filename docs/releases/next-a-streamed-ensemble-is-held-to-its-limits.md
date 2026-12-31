# A streamed ensemble is held to its limits

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program holds a streamed ensemble to its `min_confidence` and `max_tokens`.** A streamed prompt with `ensemble [a, b, c] vote majority` and a confidence floor or token limit ran to the end in a built program where `corvid run` stops it. Both now stop it with the same reason.
