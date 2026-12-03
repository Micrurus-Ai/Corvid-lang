# 2026-12-03: The Kotlin CI step falls back to a Maven mirror

**Found:** #186's platform-parity job failed in the Kotlin SDK step. Maven Central answered HTTP 429 to all five retries of #165's download, which were five seconds apart, so they gave up after 25 seconds.

**Stronger:**
- Each download now retries with curl's own doubling backoff, for up to five minutes.
- If Maven Central still refuses, a Maven path is fetched from Google's Maven Central mirror (`maven-central.storage-download.googleapis.com/maven2`).
- Every file is still checked against the SHA-256 pinned in the workflow, so a mirror's copy is accepted only if it is byte-for-byte the original.

**Checked locally:**
- the step's script parses;
- a Maven URL maps to the mirror, and the GitHub release URL is unchanged;
- the mirror's `kotlinx-serialization-core-jvm-1.7.3.jar` matches the pinned hash.
