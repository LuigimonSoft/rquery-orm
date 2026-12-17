"""Validate the SQLite test fixture before the ORM backend is implemented."""
import sqlite3
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

FIXTURE = Path(__file__).with_name("sqlite_setup.sql").read_text(encoding="utf-8")


class SQLiteFixtureTests(unittest.TestCase):
    def test_fixture_query_and_bound_value(self):
        with closing(sqlite3.connect(":memory:")) as db:
            db.execute("PRAGMA foreign_keys = ON")
            db.executescript(FIXTURE)
            rows = db.execute(
                "SELECT e.FirstName FROM Employees e "
                "JOIN Countries c ON e.CountryId = c.CountryId "
                "WHERE e.CountryId = ? ORDER BY e.HireDate DESC LIMIT 1",
                ("Mex",),
            ).fetchall()
            self.assertEqual(rows, [("Ana",)])
            payload = "O'Connor'; DROP TABLE Employees; --"
            db.execute(
                "INSERT INTO Employees VALUES (?, ?, ?, ?)",
                (10, payload, "USA", "2022-01-01 00:00:00"),
            )
            self.assertEqual(
                db.execute("SELECT FirstName FROM Employees WHERE EmployeeId = ?", (10,)).fetchone(),
                (payload,),
            )
            self.assertEqual(db.execute("SELECT COUNT(*) FROM Employees").fetchone(), (4,))

    def test_file_reopen(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "fixture.sqlite"
            with closing(sqlite3.connect(path)) as db:
                db.executescript(FIXTURE)
            with closing(sqlite3.connect(path)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM Employees").fetchone(), (3,))


if __name__ == "__main__":
    unittest.main()
