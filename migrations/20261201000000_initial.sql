CREATE TABLE jobs (
 id TEXT PRIMARY KEY NOT NULL,
 title TEXT NOT NULL,
 url TEXT NOT NULL,
 format_id TEXT NOT NULL,
 state TEXT NOT NULL CHECK(state IN ('queued','downloading','processing','verifying','completed','failed','canceled','interrupted')),
 path TEXT,
 error TEXT,
 created_at TEXT NOT NULL
);
CREATE INDEX jobs_state_created ON jobs(state,created_at);
