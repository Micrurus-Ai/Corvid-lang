"""Upgrade installed SQLite reading-list data and check the durable lease deadline."""
import argparse
from contextlib import closing
from pathlib import Path
import shutil
import sqlite3
import subprocess
from tempfile import TemporaryDirectory


MIGRATIONS = Path(__file__).resolve().parents[1] / "examples/reading_list/migrations"
TABLES = ("shelves", "proposal_items", "extraction_jobs", "extraction_items")


def verify(cli, root):
    legacy = root / "legacy"
    legacy.mkdir()
    for name in ("001_shelves.sql", "002_proposals.sql", "003_proposal_owner.sql", "004_extractions.sql"):
        shutil.copyfile(MIGRATIONS / name, legacy / name)
    database = root / "reading.sqlite"

    def migrate(command, directory):
        return subprocess.run([cli, "migrate", command, "--details", "--dir", directory, "--database", database,
                               "--state", root / "state.json"], text=True, cwd=root, check=True,
                              stdout=subprocess.PIPE).stdout

    migrate("up", legacy)
    with closing(sqlite3.connect(database)) as connection, connection:
        connection.executescript("""
            UPDATE shelves SET revision=17 WHERE shelf=2;
            INSERT INTO proposal_items VALUES ('review',2,17,NULL,NULL,'reader');
            INSERT INTO proposal_items VALUES ('anonymous',1,0,NULL,NULL,NULL);
            INSERT INTO extraction_jobs VALUES (41,'reader','Extract',3,7,1,1,11);
            INSERT INTO extraction_items VALUES (41,1,'Original',3,1,0,'Extract','Original','Edited');
            INSERT INTO extraction_items VALUES (41,2,'Pending',17,1,unixepoch()+3600,'Extract',NULL,NULL);
            INSERT INTO extraction_items VALUES (41,3,'Expired',0,1,unixepoch()-10,'Extract',NULL,NULL);
        """)
        columns = {name: ",".join(row[1] for row in connection.execute(f"PRAGMA table_info({name})"))
                   for name in TABLES}

        def rows():
            return {name: connection.execute(f"SELECT {fields} FROM {name} ORDER BY rowid").fetchall()
                    for name, fields in columns.items()}

        before = rows()
        migrate("up", MIGRATIONS)
        assert rows() == before
        for table in TABLES[1:]:
            assert connection.execute(f"SELECT COUNT(*) FROM {table} WHERE revision != 0").fetchone() == (0,)
        history = connection.execute("SELECT * FROM _corvid_migration_history").fetchall()
        migrate("up", MIGRATIONS)
        status = migrate("status", MIGRATIONS)
        assert "pending_count: 0" in status and "drift_count: 0" in status
        assert rows() == before and connection.execute("SELECT * FROM _corvid_migration_history").fetchall() == history
        connection.execute("UPDATE extraction_items SET extracted='Finished' WHERE job=41 AND shelf=2")
        try:
            connection.execute("UPDATE extraction_items SET extracted='Late' WHERE job=41 AND shelf=3")
        except sqlite3.IntegrityError as error:
            assert "Extraction reservation expired" in str(error)
        else:
            raise AssertionError("An expired lease committed a result")
        assert connection.execute("SELECT extracted FROM extraction_items WHERE shelf=3").fetchone() == (None,)
        assert connection.execute("PRAGMA foreign_key_check").fetchall() == []
        assert connection.execute("PRAGMA integrity_check").fetchone() == ("ok",)
    print("Historical SQLite data, ownership, revisions, migration replay, and lease deadlines passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    args = parser.parse_args()
    with TemporaryDirectory() as directory:
        verify(args.cli.resolve(), Path(directory))
