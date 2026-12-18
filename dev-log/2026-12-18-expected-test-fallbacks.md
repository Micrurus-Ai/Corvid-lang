# Keep an expected fallback quiet in a test

Two examples failed before the change. A successful equality check still
printed a notice, and checking one of two identical answers printed both
notices. Silencing every passing test would also hide missing recordings
that the test never checked.

The test runner keeps a notice with each call through direct returns and
local bindings. It uses the two values the assertion already compared.
A successful equality against an independent expectation clears that
call's notice. A comparison between two fallback answers clears neither.
Evals keep their short notice and applications keep the recording advice.

All ten recorded-answer CLI cases passed, including a wrong expectation,
two missing answers, a check of the answer's length and an eval. The
workspace check and VM tests passed. This changes test reporting only.
There is no built version of a test assertion to compare with the runner.

The full CLI suite passed 1,136 tests and the VM suite passed 333.
The default runs skipped one Playwright check and two timing measurements.
Corpus verification reported only the deliberate tier disagreement.

**Review fix.** A compound assignment (`answer += "!"`) or a field set on the local now stops it carrying the fallback's answer, so a test that checks the changed value still gets the notice. The test `checking_a_different_value_does_not_hide_a_missing_recording` holds it; it failed before the fix.
