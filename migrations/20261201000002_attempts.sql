ALTER TABLE jobs ADD COLUMN attempt INTEGER NOT NULL DEFAULT 1 CHECK (attempt > 0);
CREATE INDEX jobs_queue_order ON jobs(state, created_at);
