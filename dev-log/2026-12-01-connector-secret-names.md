### A connector's secret names have one rule on each side of lowering

The checker read a connector's secret names from the source's `ConnectorAuth` with its own match, and startup read them from the lowered `IrConnectorAuth` with another. Two copies of one rule drift: a new auth form, or a change to which secrets one reads, could leave the checker validating names that startup never asks the secret store for, or the other way round.

**Now:**
- **One method each side:** `ConnectorAuth::secret_names` and `IrConnectorAuth::secret_names`, both exhaustive matches, so a new auth form does not compile until both answer for it. The checker's empty-name rule and `connector_startup::connector_secret_names` read them.
- **A sync test:** `crates/corvid-driver/tests/connector_secret_names.rs` declares a bearer, a header and a basic connector, and holds the declared and lowered names equal for each.

The two types stay separate, since the IR carries plain strings and the source carries spans. The single rule per side, with the test between them, is the roadmap's "one function both read, or a sync test".

**Proof:** the sync test passes, as do the checker's and driver's 24 connector tests.
