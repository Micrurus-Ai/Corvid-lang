-- The worker can spend time waiting for a writer after sampling its clock.
-- Recheck the deadline at the write, including writes from another process.
CREATE TRIGGER extraction_completion_deadline
BEFORE UPDATE OF extracted ON extraction_items
WHEN OLD.extracted IS NULL AND NEW.extracted IS NOT NULL
     AND OLD.lease_until <= unixepoch()
BEGIN
    SELECT RAISE(ABORT, 'Extraction reservation expired');
END;
