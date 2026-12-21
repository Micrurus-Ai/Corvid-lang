-- `extraction_jobs`: index (owner, id) for the queries in `latest_job`, `may_start`.
-- The SQLite migrations add it in 007; without it, a program that calls
-- `latest_job` or `may_start` does not start on PostgreSQL.
CREATE INDEX IF NOT EXISTS extraction_jobs_by_owner_id ON extraction_jobs (owner, id);
