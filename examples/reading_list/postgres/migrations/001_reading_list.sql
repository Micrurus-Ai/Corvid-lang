CREATE TABLE shelves (
    shelf BIGINT PRIMARY KEY CHECK (shelf BETWEEN 1 AND 3),
    title TEXT NOT NULL,
    revision BIGINT NOT NULL DEFAULT 0
);
INSERT INTO shelves (shelf, title) VALUES
    (1, 'The Odyssey'), (2, 'Persuasion'), (3, 'Frankenstein');


CREATE TABLE proposal_items (
    proposal_key TEXT NOT NULL,
    shelf BIGINT NOT NULL REFERENCES shelves(shelf),
    base_revision BIGINT NOT NULL,
    applied_title TEXT,
    outcome TEXT CHECK (outcome IN ('Saved', 'Conflict')),
    owner TEXT,
    revision BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (proposal_key, shelf)
);

CREATE TABLE extraction_jobs (
    id BIGINT PRIMARY KEY,
    owner TEXT NOT NULL,
    instruction TEXT NOT NULL,
    budget BIGINT NOT NULL CHECK (budget BETWEEN 1 AND 12),
    estimated_microusd BIGINT NOT NULL CHECK (estimated_microusd BETWEEN 0 AND 1000000000),
    spent BIGINT NOT NULL DEFAULT 0 CHECK (spent BETWEEN 0 AND budget),
    paused BIGINT NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 0,
    revision BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX extraction_owner ON extraction_jobs(owner, id);

CREATE TABLE extraction_items (
    job BIGINT NOT NULL REFERENCES extraction_jobs(id),
    shelf BIGINT NOT NULL,
    source_title TEXT NOT NULL,
    source_revision BIGINT NOT NULL,
    attempt BIGINT NOT NULL DEFAULT 0,
    lease_until BIGINT NOT NULL DEFAULT 0,
    used_instruction TEXT,
    extracted TEXT,
    correction TEXT,
    revision BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (job, shelf)
);

CREATE VIEW extraction_progress AS
SELECT i.*, j.instruction, j.paused,
    CASE WHEN extracted IS NOT NULL THEN 'Completed'
         WHEN lease_until > FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::bigint THEN 'In flight'
         WHEN spent >= budget THEN 'Skipped'
         ELSE 'Pending' END AS state
FROM extraction_items i JOIN extraction_jobs j ON j.id = i.job;

CREATE FUNCTION check_extraction_deadline() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.extracted IS NULL AND NEW.extracted IS NOT NULL
       AND OLD.lease_until <= FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::bigint THEN
        RAISE EXCEPTION 'Extraction reservation expired';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER extraction_completion_deadline
BEFORE UPDATE OF extracted ON extraction_items
FOR EACH ROW EXECUTE FUNCTION check_extraction_deadline();
