-- Preserve all committed data, outstanding reviews, and worker leases.
ALTER TABLE proposal_items ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE extraction_jobs ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE extraction_items ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
