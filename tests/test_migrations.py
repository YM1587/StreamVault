"""SQLite schema compatibility checks that require no third-party services."""

import sqlite3
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MIGRATIONS = sorted((ROOT / "migrations").glob("*.sql"))


class MigrationTests(unittest.TestCase):
    def test_settings_and_jobs_survive_restart(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "streamvault.db"
            with sqlite3.connect(database) as connection:
                for migration in MIGRATIONS:
                    connection.executescript(migration.read_text(encoding="utf-8"))
                connection.execute(
                    "INSERT INTO preferences(id,destination,concurrency,theme) VALUES(1, ?, 2, 'dark')", (directory,)
                )
                connection.execute(
                    """INSERT INTO jobs
                    (id,title,url,format_id,state,created_at,destination,format_json)
                    VALUES(?,?,?,?,?,?,?,?)""",
                    (
                        "job-one",
                        "Synthetic fixture",
                        "https://example.com/fixture",
                        "video",
                        "downloading",
                        "2026-12-01T00:00:00Z",
                        directory,
                        '{"id":"video"}',
                    ),
                )
            with sqlite3.connect(database) as connection:
                connection.execute(
                    "UPDATE jobs SET state='interrupted' WHERE state IN "
                    "('downloading','processing','verifying')"
                )
                self.assertEqual(
                    connection.execute("SELECT state,attempt FROM jobs").fetchone(),
                    ("interrupted", 1),
                )
                self.assertEqual(
                    connection.execute(
                        "SELECT destination,concurrency,theme FROM preferences"
                    ).fetchone(),
                    (directory, 2, "dark"),
                )
                connection.execute(
                    "UPDATE jobs SET attempt=attempt+CASE WHEN state='interrupted' "
                    "THEN 0 ELSE 1 END,state='queued',error=NULL,path=NULL "
                    "WHERE id='job-one' AND state IN ('failed','canceled','interrupted')"
                )
                self.assertEqual(
                    connection.execute("SELECT state,attempt FROM jobs").fetchone(),
                    ("queued", 1),
                )
                connection.execute("UPDATE jobs SET state='failed' WHERE id='job-one'")
                connection.execute(
                    "UPDATE jobs SET attempt=attempt+CASE WHEN state='interrupted' "
                    "THEN 0 ELSE 1 END,state='queued' "
                    "WHERE id='job-one' AND state IN ('failed','canceled','interrupted')"
                )
                self.assertEqual(
                    connection.execute("SELECT state,attempt FROM jobs").fetchone(),
                    ("queued", 2),
                )

    def test_quality_upgrade_preserves_destination_and_remembers_choice(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "preferences.db"
            with sqlite3.connect(database) as connection:
                for migration in MIGRATIONS:
                    if migration.name == "20261203000000_quality.sql": break
                    connection.executescript(migration.read_text())
                connection.execute("INSERT INTO preferences VALUES(1, '/saved', 2, 'light')")
                connection.executescript((ROOT / "migrations/20261203000000_quality.sql").read_text())
                self.assertEqual(connection.execute("SELECT destination,theme,quality FROM preferences").fetchone(), ("/saved", "dark", "best"))
                connection.execute("UPDATE preferences SET quality='1080'")
            with sqlite3.connect(database) as connection:
                self.assertEqual(connection.execute("SELECT quality FROM preferences").fetchone()[0], "1080")

    def test_media_details_upgrade_preserves_downloads(self):
        with sqlite3.connect(":memory:") as connection:
            for migration in MIGRATIONS[:-1]:
                connection.executescript(migration.read_text())
            connection.execute("INSERT INTO jobs(id,title,url,format_id,state,created_at,path) VALUES('old','Saved','https://example.com/video','137','completed','2026-12-03','/saved/video.mp4')")
            connection.executescript(MIGRATIONS[-1].read_text())
            self.assertEqual(connection.execute("SELECT title,path,details_checked,channel,playlist_url FROM jobs").fetchone(), ('Saved','/saved/video.mp4',0,None,None))

    def test_history_removal_keeps_downloaded_media(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "saved.mp4"
            output.write_bytes(b"user media placeholder")
            with sqlite3.connect(":memory:") as connection:
                for migration in MIGRATIONS:
                    connection.executescript(migration.read_text(encoding="utf-8"))
                connection.execute(
                    """INSERT INTO jobs(id,title,url,format_id,state,created_at,path)
                    VALUES('done','Saved','https://example.com/video','best','completed','2026-12-01',?)""",
                    (str(output),),
                )
                connection.execute(
                    "DELETE FROM jobs WHERE id='done' AND state IN "
                    "('completed','failed','canceled','interrupted')"
                )
                self.assertEqual(connection.execute("SELECT count(*) FROM jobs").fetchone()[0], 0)
            self.assertEqual(output.read_bytes(), b"user media placeholder")


if __name__ == "__main__":
    unittest.main()
