ALTER TABLE preferences ADD COLUMN quality TEXT NOT NULL DEFAULT 'best';
UPDATE preferences SET theme='dark';
