# An answer from the prompt cache is in a held request's record

## Fixed

**A request that used a `cacheable` prompt's saved answer can be approved after the server restarts.** It was refused as work that had changed, and could only be denied. A durable job that runs again is given the saved answer it went on from.

**An answer kept for a durable job or a held request keeps the model's confidence.** Given back when the job ran again or the request was approved, it counted as certain, so a later step that asks a person below a confidence could go on without asking.
