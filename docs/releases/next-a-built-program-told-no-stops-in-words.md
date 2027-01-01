# A built program told no stops in words

## Fixed

- **Answering "no" to an approval at the terminal stops a built program** with the sentence and the source line `corvid run` shows, and exit code `1`. It ended with "Illegal instruction" and `132`, as if the binary were broken. The same happened when nobody was there to answer. The work behind the `approve` was not done then either. Built servers were not affected.
