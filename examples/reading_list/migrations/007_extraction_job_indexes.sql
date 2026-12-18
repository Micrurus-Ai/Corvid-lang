-- Planned by `corvid migrate plan` from examples/reading_list/src/extract.cor. Review before `corvid migrate up`.

-- `extraction_jobs`: index (owner, id) for the queries in `latest_job`, `may_start`.
CREATE INDEX IF NOT EXISTS "extraction_jobs_by_owner_id" ON "extraction_jobs" ("owner", "id");
-- `extraction_jobs`: index (paused, id) for the queries in `choose_lease`.
CREATE INDEX IF NOT EXISTS "extraction_jobs_by_paused_id" ON "extraction_jobs" ("paused", "id");

