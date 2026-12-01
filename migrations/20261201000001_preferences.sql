ALTER TABLE jobs ADD COLUMN destination TEXT;
ALTER TABLE jobs ADD COLUMN format_json TEXT;

CREATE TABLE preferences (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    destination TEXT NOT NULL,
    concurrency INTEGER NOT NULL CHECK (concurrency BETWEEN 1 AND 5),
    theme TEXT NOT NULL CHECK (theme IN ('dark', 'light'))
);
