-- `extraction_jobs`: index (paused, id) for the queries in `choose_lease`.
CREATE INDEX IF NOT EXISTS extraction_jobs_by_paused_id ON extraction_jobs (paused, id);
