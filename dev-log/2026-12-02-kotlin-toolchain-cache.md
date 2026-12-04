# 2026-12-02: Cache and pin the Kotlin toolchain in CI

**What changed.**
- **The trigger:** the platform-parity job's Kotlin step failed on #163 because Maven Central answered HTTP 429 while the job fetched a kotlinx-serialization jar. Reported by the Mac session.
- **Retries:** downloads retry five times, waiting five seconds between tries, including on HTTP errors.
- **Cache:** the Kotlin compiler zip and the two jars are cached with `actions/cache`, keyed on their versions, so most runs fetch nothing.
- **Pinned hashes:**
  - each file is now checked against a SHA-256 written in the workflow, on every run, cached or downloaded;
  - before this, the job checked each file against a checksum fetched from the same server, which proves only that the download completed;
  - a poisoned cache or a changed upstream file now stops the job.
- **Versions:**
  - they are set once, in a step that writes them to the job environment, where both the cache key and the script read them;
  - changing a version means changing its hash beside it.

**Checked locally:**
- the step's script parses with `bash -n`;
- a cached jar passes against its pinned hash, and a file with the wrong hash is refused.
