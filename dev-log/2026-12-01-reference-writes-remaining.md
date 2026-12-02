# 2026-12-01: Every reference app's writes run end to end (reference-app writes RW-2 to RW-6)

**What shipped.**
- **The other four reference apps** now send their five dangerous writes through a connector with `modes: [mock, real]`, a bearer token secret and a `mock:` receipt per operation, as customer support did in RW-1:

  | App | Connector | Secret |
  | --- | --- | --- |
  | code maintenance | `git_host` | `GIT_HOST_TOKEN` |
  | finance operations | `payments` | `PAYMENTS_TOKEN` |
  | personal executive | `workspace` | `WORKSPACE_TOKEN` |
  | personal knowledge | `knowledge_hub` | `KNOWLEDGE_HUB_TOKEN` |

- **The mock receipts are written from the receipt and request types,** one rule for all twenty operations:
  - `status` is `"mock"`;
  - a field the request carries under the same name and type is echoed;
  - any other text field reads `mock-<field>`, and a number reads `0`.
- **`reference_app_writes.rs` runs one approval end to end per app** under `corvid serve --mode mock`: the write is queued, a granted reviewer approves it, and the mock receipt comes back. Serve refuses to start without a mode.
- **The tests that deploy the executive app** state `--connector-mode mock`, and the tests that pinned `tool <name>(` now pin `operation <name>(`.
- **RW-6, the runbooks:** all four boot with `--mode mock`, deploy with `--connector-mode`, list the new secret for real mode, and describe the connector.

**Why.** Each app's writes had no implementation, so no reference app could show its approvals working. The [proposal](../docs/proposals/reference-app-writes-as-connectors.md) explains why mock is a mode the operator names, never a default.

**Result.** Every reference app now runs request, approval and receipt out of the box, with `corvid auth grant reviewer --to <actor>` and `--mode mock`. No reference app can fake a write unless its operator says so.
