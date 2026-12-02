# 2026-12-01: Every reference app's adversarial program is checked for its promised refusal

**What was wrong.** Each reference app ships `adversarial/*.cor` programs that call a dangerous write without `approve` and say, in an `Expected:` comment, which code the compiler refuses them with. `reference_apps.rs` only counted the files. A fixture could compile cleanly, or promise the wrong code, and nothing noticed:
- `personal_executive_agent/adversarial/ungated_share.cor` promised `E0202`, but the compiler answers `E0101`;
- `ungated_send.cor` named no code at all.

Found 2026-12-01 by the runbook audits.

**What shipped.**
- **A test:** `reference_apps::every_adversarial_program_is_refused_with_the_code_it_promises` runs every reference app's `adversarial/*.cor` through `corvid check`. It requires the run to fail with exactly the one code the fixture's `Expected:` line names. A fixture that names none, or names several, fails the test.
- **The two fixtures are fixed,** and the five runbooks now say CI checks them, instead of "run them by hand".

**Decision.** The expected code lives in the fixture's own comment, not in a table in the test. A new fixture is checked as soon as it is added, and its reader sees the promise beside the program that makes it.
