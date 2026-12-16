### A development sign-in survives a restart

**Why.** With `--dev-sign-in` and a data directory, a request held for approval survived a restart and the person who asked did not: development sign-ins were kept in memory, so approving the held request answered `requester_lost_access` (readiness item 173). Approvals that survive a restart could not be tried on one's own computer.

**What changed.** A server started with `--dev-sign-in` and a data directory keeps its users and sessions in a file of its own there, `dev-sign-in.sqlite`. A server started without the flag opens only `auth.sqlite`, as before, so a development user, signed in as any role by typing a name, never exists for it. Without a data directory everything is in memory, as before.

**Tested.** A new served test: sign in, restart with the flag, the same session still names the person and a second person can sign in; restart without the flag, the session means nothing (401). The test that holds `auth.sqlite` is never made under the flag still passes. Three served test files (11 tests) and the runtime's sign-in tests (36). The new test failed before the fix. On Linux.

**Not tested.** The tester's whole path (ask, restart, approve as a second person) was not driven end to end; the test holds the part that was broken, that the person who asked still exists.

**Found, and filed.** A server's CSRF secret is made afresh at each start unless `CORVID_CSRF_SECRET` is set. After any restart, a signed-in person's next write is refused until they sign in again, on a real server with a data directory too. Stronger: a server with a data directory keeps its secret there, or says at start that it has none. It goes on the readiness list with this item's tick.

**Both tiers.** `--dev-sign-in` is a flag of `corvid serve` for one's own computer; a built server has no such page, and opens `auth.sqlite` only.
