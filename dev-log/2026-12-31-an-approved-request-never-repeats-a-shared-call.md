# An approved request never repeats a call two imports shared the name of

When two imports of a program that read alike were given names of their own, two cases of an earlier release's record were tested: a job, and a request held for approval on its first run. The third was not: the same request run again after a person approved it.

It was already safe. Before its last approved step, a request stops at any call its record does not hold, and a call under its new name is one. This adds the test that holds it: the call is not made, nothing is recorded, and the reviewer is told which call it was. Nothing else changes.

The test passes with no change to the runtime, so there was no failing run to see first.

**Tested, on Windows, 2026-12-31.** The held request, job journal and Python call tests of `corvid-runtime`, 15 pass, the new one among them; the launch check.

**Not tested.** The rest of the suite, since only a test was added. A real change of release with a request held across it: the test gives the record the name an earlier release wrote.
