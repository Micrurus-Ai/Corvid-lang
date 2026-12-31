# An answer from the prompt cache is in a held request's record

## Fixed

**A request that used a `cacheable` prompt's saved answer can be approved after the server restarts.** It was refused as work that had changed, and could only be denied. A durable job that runs again is given the saved answer it went on from.
