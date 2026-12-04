# 2026-12-03: Revoking a grant ends the requests made under it

**What changed (assistant authority B11-4).** When a person revokes a grant they gave an assistant, every request the assistant made under it that still waits for the person is ended at once:
- recorded as revoked in the person's activity history;
- traced as `assistant.confirmation` with status `revoked`;
- its confirm link answers `404`, as for any decided request.

Before, such a request still appeared as pending until the person tried to confirm it and was refused with `410`. Nothing could run, because only that person can confirm, but the history showed a request from an assistant they had already cut off.

**How:**
- `ActivityStore::end_confirmations_under(delegation)` selects and deletes the grant's waiting requests in one transaction. An index on the grant makes this fast at scale.
- The revoke route records each one through the same `decided` path the confirm route uses.
- The waiting-request row is now read by one function, `waiting_row`, which both readers share.

**Expiry** still refuses at the decision: a request under a grant that has expired answers `410 grant_revoked`. Every request expires within 15 minutes anyway, so no sweep is needed.

**Three tiers:** the person's page and their assistant see the same history. The page has no pending request to offer, and the assistant learns from `404` that the request is gone.

**Tests:**
- `revoking_a_grant_ends_the_requests_made_under_it` (serve): the history says revoked before anyone decides, and confirming answers `404`.
- `ending_a_grants_requests_leaves_the_others_waiting` (store): another grant's requests and the person's own still wait.
