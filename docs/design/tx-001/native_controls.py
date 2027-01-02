"""TX-001 native controls, NOT ORM acceptance tests. Python 3.10+."""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent
BASE = [(1, "baseline")]
COMMITTED = BASE + [(10, "first"), (11, "second")]
RECOVERED = COMMITTED + [(40, "recovery")]
PROBE = "rquery_tx_probe"
INDEPENDENT = "rquery_tx_independent"


def require(ok, label):
    if not ok:
        raise AssertionError(label)


def config(engine):
    db = os.environ.get("TX001_DATABASE", "")
    require(os.environ.get("TX001_CONFIRM_DISPOSABLE") == "yes", "disposable database opt-in missing")
    require(re.fullmatch(r"rquery_tx001_[a-z0-9]{8,32}", db), "invalid test database name")
    dsn = os.environ.get("TX001_DSN")
    require(dsn, "test DSN missing")
    if engine == "postgresql":
        import psycopg
        return db, psycopg, lambda: psycopg.connect(dsn, connect_timeout=5), (
            "SELECT current_database(), pg_backend_pid(), current_setting('server_version')",
            "%s", "SET LOCAL statement_timeout = '5s'"
        )
    import pyodbc
    def connect():
        c = pyodbc.connect(dsn, timeout=5, autocommit=False)
        c.timeout = 5
        return c
    pyodbc.pooling = False
    return db, pyodbc, connect, (
        "SELECT DB_NAME(), @@SPID, CONVERT(varchar(64), SERVERPROPERTY('ProductVersion'))",
        "?", "SET LOCK_TIMEOUT 5000"
    )


def observe(c, table):
    # Only hard-coded fixture table names reach this query.
    require(table in (PROBE, INDEPENDENT), "invalid fixture table")
    return [(int(id_), str(label)) for id_, label in c.execute(
        f"SELECT id, label FROM {table} ORDER BY id"
    ).fetchall()]


def is_duplicate(engine, error):
    if engine == "postgresql":
        return error.sqlstate == "23505"
    return (len(error.args) >= 2 and error.args[0] == "23000" and
            re.search(r"\((?:2627|2601)\)", str(error.args[1])) is not None)


def run(engine):
    db, driver, connect, (identity, marker, timeout_sql) = config(engine)
    insert = f"INSERT INTO {PROBE} (id, label) VALUES ({marker}, {marker})"
    def start(stack, connection):
        cursor = stack.enter_context(closing(connection.cursor()))
        actual, sid, version = cursor.execute(identity).fetchone()
        require(actual == db, "connection landed on the wrong database")
        # End any transaction started by the identity query.
        connection.commit()
        return cursor, sid, str(version)

    from contextlib import ExitStack
    with ExitStack() as stack:
        setup_db = stack.enter_context(closing(connect()))
        setup, _, version = start(stack, setup_db)
        setup.execute(timeout_sql)
        # No DROP, replace, or reuse; conflicting fixtures must fail.
        fixture = "\n".join(line for line in (ROOT / f"{engine}-fixture.sql")
                            .read_text(encoding="utf-8").splitlines()
                            if not line.lstrip().startswith("--"))
        for stmt in fixture.split(";"):
            if stmt.strip():
                setup.execute(stmt)
        setup.execute(f"CREATE TABLE {INDEPENDENT} (id INTEGER PRIMARY KEY, label VARCHAR(64) NOT NULL)")
        setup_db.commit()

        obs_db = stack.enter_context(closing(connect()))
        obs, obs_id, _ = start(stack, obs_db)
        normal_db = stack.enter_context(closing(connect()))
        normal, normal_id, _ = start(stack, normal_db)
        def rows(expected, phase, table=PROBE):
            obs.execute("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            obs.execute(timeout_sql)
            require(observe(obs, table) == expected, phase)
            obs_db.commit()

        def new_tx(local):
            c = local.enter_context(closing(connect()))
            cur, sid, _ = start(local, c)
            require(len({sid, normal_id, obs_id}) == 3, "live sessions are not distinct")
            cur.execute(timeout_sql)
            return c, cur

        rows(BASE, "baseline rows differ")
        with ExitStack() as tx:
            c, w = new_tx(tx)
            for item in COMMITTED[1:]:
                w.execute(insert, item)
            # PostgreSQL READ COMMITTED yields only committed rows. SQL Server can
            # block under its default locking; do not treat a timeout as evidence.
            if engine == "postgresql":
                rows(BASE, "dirty read before commit")
            c.commit()
        rows(COMMITTED, "commit rows differ")

        with ExitStack() as tx:
            c, w = new_tx(tx)
            w.execute(insert, (20, "must-not-persist"))
            try:
                w.execute(insert, (1, "must-not-overwrite"))
            except driver.Error as err:
                require(is_duplicate(engine, err), "wrong native duplicate-key classification")
            else:
                raise AssertionError("duplicate key was unexpectedly accepted")
            c.rollback()
        rows(COMMITTED, "native rollback rows differ")

        with ExitStack() as tx:
            c, w = new_tx(tx)
            w.execute(insert, (30, "must-not-persist"))
            normal.execute(timeout_sql)
            normal.execute(f"INSERT INTO {INDEPENDENT} (id, label) VALUES ({marker}, {marker})",
                           (1, "separate"))
            normal_db.commit()
            c.rollback()
        rows(COMMITTED, "explicit rollback rows differ")
        rows([(1, "separate")], "independent commit missing", INDEPENDENT)

        with ExitStack() as tx:
            c, w = new_tx(tx)
            w.execute(insert, RECOVERED[-1])
            c.commit()
        rows(RECOVERED, "follow-up commit rows differ")

    return {"engine": engine, "server_version": version,
            "evidence": "native-control-only", "driver_version": driver.__version__ if hasattr(driver, "__version__") else driver.version,
            "checks": ["commit", "duplicate-key rollback", "explicit rollback",
                       "distinct live sessions", "independent commit", "follow-up commit"] +
                      (["pre-commit visibility"] if engine == "postgresql" else [])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", choices=("postgresql", "sqlserver"))
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.engine), sort_keys=True))
    except AssertionError as error:
        sys.exit(f"TX-001 assertion failed: {error}")
    except Exception as error:
        # Avoid outputting driver strings/config, which may contain secrets.
        sys.exit(f"TX-001 setup or execution failed ({type(error).__name__})")


if __name__ == "__main__":
    main()
