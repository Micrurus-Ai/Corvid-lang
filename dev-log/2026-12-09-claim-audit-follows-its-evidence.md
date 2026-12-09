### `corvid claim audit` follows a claim's evidence

**Found.** In the old `corvid/local-workspace-2026-11-21` snapshot, brought over at the owner's request. On `main` a claim row passed the audit when its evidence cell contained a backtick or a square bracket, whatever they held, and an inventory with no claim rows passed with nothing checked.

**What changed.** A claim's evidence has to lead somewhere:

- every file a row links to exists (a link to a web address is not counted either way);
- and at least one cell names something that can be run or opened: a `cargo test | run | build | check | bench` command, a `corvid` command that exists, an existing file, or a guarantee by its id.

A commit id in backticks is no longer evidence. An inventory with no claim rows is a finding.

**What the real inventory said.** Seven of the 56 rows in `docs/meta/launch-claim-audit.md` failed: one named a workflow file without linking it, and six gave a slice name as their only evidence. Each feature exists with tests; the rows now link the workflow, and the implementation file that holds the tests. No claim was found to be false.

**Decision.** The `corvid` commands are read from the command line's own definition and not from a list written here, so a renamed command fails the audit. Building that definition needs more stack than a test thread has, so it is built once on a thread that has it.

**Also held here, from the snapshot.** Two tests `main` had no equivalent for: an inline `Result` argument takes its types from the parameter through nested constructors (passes unchanged), and a public alias publishes the private record it is made of in the contract. The second was changed in one respect: the snapshot expected the alias to be a schema of its own, and on `main` an alias is the type it names, so the test asserts that the private record is published and the alias is not.

**Proof.** `evidence_that_leads_nowhere_is_a_finding` (five rows that must fail, four that must pass); the repository's own inventory audited by `claim_audit_inventory_is_machine_checked_and_aligned`.

**Not checked.** That a `cargo test ...` command named as evidence still selects a test; the audit accepts the command's shape. Filed on the roadmap.
