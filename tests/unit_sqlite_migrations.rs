use rquery_orm::{connect_sqlite, DatabaseRef};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "rquery-migration-{}-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const FIRST: &str = "CREATE TABLE records(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(1);";
const SECOND: &str = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO extra VALUES(2);";

#[tokio::test]
async fn migrations_persist_and_repeat_without_duplicate_data() {
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FIRST)]).await.unwrap();
    db.migrate(&[(1, FIRST)]).await.unwrap();
    db.close().await.unwrap();
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(db.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }).await.unwrap();
}

#[tokio::test]
async fn failed_migration_rolls_back_schema_data_and_version() {
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FIRST)]).await.unwrap();
    assert!(db.migrate(&[(1, FIRST), (2, "CREATE TABLE extra(id); INSERT INTO records VALUES(2); INSERT INTO missing VALUES(3);")]).await.is_err());
    db.close().await.unwrap();
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(db.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(db.query_row("SELECT count(*) FROM sqlite_schema WHERE name='extra'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }).await.unwrap();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FIRST), (2, SECOND)]).await.unwrap();
    assert!(db.migrate(&[(1, FIRST)]).await.is_err());
    db.close().await.unwrap();
}

#[tokio::test]
async fn invalid_sequence_and_transaction_escape_are_rejected() {
    let DatabaseRef::Sqlite(db) = connect_sqlite(":memory:").await.unwrap() else { panic!() };
    for list in [vec![(0, FIRST)], vec![(2, FIRST)], vec![(1, FIRST), (1, SECOND)]] {
        assert!(db.migrate(&list).await.is_err());
    }
    for sql in ["CREATE TABLE records(id); COMMIT;", "PRAGMA main.user_version=99;", "ATTACH DATABASE ':memory:' AS other;"] {
        assert!(db.migrate(&[(1, sql)]).await.is_err());
    }
    db.migrate(&[(1, FIRST)]).await.unwrap();
}

const FK_FIRST: &str = "CREATE TABLE parent(id INTEGER PRIMARY KEY); INSERT INTO parent VALUES(1);";
const FK_VALID: &str = "CREATE TABLE child(id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id)); INSERT INTO child VALUES(10, 1);";

async fn assert_fk_state(fixture: &Fixture, version: i32) {
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        assert_eq!(db.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), version);
        let mut stmt = db.prepare("SELECT id FROM parent ORDER BY id").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(rows, vec![1]);
        let mut stmt = db.prepare("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name").unwrap();
        let tables = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        if version == 1 {
            assert_eq!(tables, vec!["parent"]);
        } else {
            assert_eq!(tables, vec!["child", "parent"]);
            let mut stmt = db.prepare("SELECT id, parent_id FROM child ORDER BY id").unwrap();
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
            assert_eq!(rows, vec![(10, 1)]);
        }
    }).await.unwrap();
}

#[tokio::test]
async fn migration_requires_foreign_key_enforcement_before_ledger_advance() {
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FK_FIRST)]).await.unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF").await.unwrap();
    let result = db.migrate(&[(1, FK_FIRST), (2, FK_VALID)]).await;
    db.close().await.unwrap();
    assert_fk_state(&fixture, 1).await;
    assert!(result.is_err(), "migration must reject disabled foreign-key enforcement even for valid SQL");
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FK_FIRST), (2, FK_VALID)]).await.unwrap();
    db.close().await.unwrap();
    assert_fk_state(&fixture, 2).await;
}

async fn foreign_key_failure(deferred: bool) {
    use rquery_orm::SqliteMigrationError;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FK_FIRST)]).await.unwrap();
    let clause = if deferred { "DEFERRABLE INITIALLY DEFERRED" } else { "" };
    let sql = format!("CREATE TABLE child(id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id) {clause}); INSERT INTO child VALUES(10, 1); INSERT INTO child VALUES(11, 999);");
    let error = db.migrate(&[(1, FK_FIRST), (2, &sql)]).await.unwrap_err();
    let typed = error.downcast_ref::<SqliteMigrationError>().unwrap();
    if deferred {
        assert!(matches!(typed, SqliteMigrationError::Commit { version: 2, code: Some(rusqlite::ErrorCode::ConstraintViolation) }), "{typed:?}");
    } else {
        assert!(matches!(typed, SqliteMigrationError::Apply { version: 2, code: Some(rusqlite::ErrorCode::ConstraintViolation) }), "{typed:?}");
    }
    // Reopen independently while the original handle remains available for reuse.
    assert_fk_state(&fixture, 1).await;
    db.migrate(&[(1, FK_FIRST), (2, FK_VALID)]).await.unwrap();
    db.close().await.unwrap();
    assert_fk_state(&fixture, 2).await;
}

#[tokio::test]
async fn immediate_foreign_key_failure_is_apply_and_rolls_back() {
    foreign_key_failure(false).await;
}

#[tokio::test]
async fn deferred_foreign_key_failure_is_commit_and_rolls_back() {
    foreign_key_failure(true).await;
}

async fn assert_ledger_state(fixture: &Fixture, version: i32, extra: bool) {
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        assert_eq!(db.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), version);
        let mut stmt = db.prepare("SELECT name, sql FROM main.sqlite_schema WHERE type='table' ORDER BY name").unwrap();
        let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        let mut expected = vec![("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())];
        if extra {
            expected.insert(0, ("extra".to_owned(), "CREATE TABLE extra(id INTEGER PRIMARY KEY)".to_owned()));
        }
        assert_eq!(schema, expected);
        let mut stmt = db.prepare("SELECT id FROM records ORDER BY id").unwrap();
        assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(), vec![1]);
        if extra {
            let mut stmt = db.prepare("SELECT id FROM extra ORDER BY id").unwrap();
            assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap(), vec![2]);
        }
    }).await.unwrap();
}

#[tokio::test]
async fn one_call_commits_v1_and_rolls_back_v2_then_retries_durably() {
    use rquery_orm::SqliteMigrationError;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    let bad = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO extra VALUES(2); INSERT INTO records VALUES(3); INSERT INTO missing VALUES(4);";
    let error = db.migrate(&[(1, FIRST), (2, bad)]).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Apply { version: 2, .. })));
    db.close().await.unwrap();
    assert_ledger_state(&fixture, 1, false).await;
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[(1, FIRST), (2, SECOND)]).await.unwrap();
    db.migrate(&[(1, FIRST), (2, SECOND)]).await.unwrap();
    let error = db.migrate(&[(1, FIRST)]).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::UnsupportedVersion { found: 2, supported: 1 })));
    db.close().await.unwrap();
    assert_ledger_state(&fixture, 2, true).await;
}

#[tokio::test]
async fn unsupported_preseeded_versions_preserve_state_and_handle() {
    use rquery_orm::SqliteMigrationError;
    for found in [-1, 3] {
        let fixture = Fixture::new();
        let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
        db.execute_batch(FIRST).await.unwrap();
        db.execute_batch(&format!("PRAGMA main.user_version={found}")).await.unwrap();
        let error = db.migrate(&[(1, FIRST), (2, SECOND)]).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::UnsupportedVersion { found: actual, supported: 2 }) if *actual == found));
        assert_ledger_state(&fixture, found, false).await;
        db.execute_batch("SELECT id FROM records").await.unwrap();
        db.close().await.unwrap();
        assert_ledger_state(&fixture, found, false).await;
    }
}

#[tokio::test]
async fn invalid_sequences_are_rejected_before_any_write() {
    use rquery_orm::SqliteMigrationError;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    for list in [vec![(0, FIRST)], vec![(2, FIRST), (1, SECOND)], vec![(1, FIRST), (3, SECOND)], vec![(1, FIRST), (1, SECOND)], vec![(1, FIRST), (0, SECOND)]] {
        let error = db.migrate(&list).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::InvalidSequence)));
        let path = fixture.0.clone();
        tokio::task::spawn_blocking(move || {
            let db = rusqlite::Connection::open(path).unwrap();
            assert_eq!(db.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 0);
            assert_eq!(db.query_row("SELECT count(*) FROM main.sqlite_schema", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        }).await.unwrap();
    }
    db.migrate(&[(1, FIRST)]).await.unwrap();
    db.close().await.unwrap();
    assert_ledger_state(&fixture, 1, false).await;
}

#[tokio::test]
async fn independent_migrators_recheck_ledger_after_bounded_writer_contention() {
    use rquery_orm::SqliteMigrationError;
    use std::time::Duration;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(first) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    let DatabaseRef::Sqlite(second) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    // A native independent connection holds the writer lock until the contender
    // has actually returned. Channels establish ordering, not scheduler sleeps.
    let (locked_tx, locked_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let path = fixture.0.clone();
    let holder = tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        locked_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(20)).unwrap();
        db.execute_batch("ROLLBACK").unwrap();
    });
    tokio::time::timeout(Duration::from_secs(10), locked_rx).await.unwrap().unwrap();
    let result = tokio::time::timeout(Duration::from_secs(10), second.migrate(&[(1, FIRST), (2, SECOND)])).await;
    release_tx.send(()).unwrap();
    holder.await.unwrap();
    let error = result.expect("writer contention must be bounded").unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Begin(Some(rusqlite::ErrorCode::DatabaseBusy)))));
    // Neither migration may have written anything before acquiring the lock.
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let db = rusqlite::Connection::open(path).unwrap();
        assert_eq!(db.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 0);
        assert_eq!(db.query_row("SELECT count(*) FROM main.sqlite_schema", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }).await.unwrap();
    // Both ORM handles compete on the same complete list after release.
    // The previously busy handle explicitly retries; neither may duplicate DDL/DML.
    let migrations = [(1, FIRST), (2, SECOND)];
    let barrier = tokio::sync::Barrier::new(2);
    let (a, b) = tokio::time::timeout(Duration::from_secs(15), async {
        tokio::join!(
            async { barrier.wait().await; first.migrate(&migrations).await },
            async { barrier.wait().await; second.migrate(&migrations).await }
        )
    }).await.unwrap();
    a.unwrap();
    b.unwrap();
    first.close().await.unwrap();
    second.close().await.unwrap();
    assert_ledger_state(&fixture, 2, true).await;
}

const ALTER_FIRST: &str = "CREATE TABLE records(id INTEGER PRIMARY KEY, label TEXT NOT NULL, obsolete INTEGER); INSERT INTO records VALUES(1, 'alpha', 10), (2, 'beta', 20);";

async fn assert_main_alter(
    sql: &str,
    table: &'static str,
    ddl: &'static str,
    projection: &'static str,
    expected: Vec<(i64, String, Option<i64>)>,
) {
    use std::time::Duration;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    let migrations = [(1, ALTER_FIRST), (2, sql)];
    // Establish a durable baseline independently of the ALTER under test.
    tokio::time::timeout(Duration::from_secs(10), db.migrate(&migrations[..1])).await.unwrap().unwrap();
    let result = tokio::time::timeout(Duration::from_secs(10), db.migrate(&migrations)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), db.close()).await.unwrap().unwrap();
    let applied = result.is_ok();
    let path = fixture.0.clone();
    tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || {
        let native = rusqlite::Connection::open(path).unwrap();
        let version: i32 = native.query_row("PRAGMA main.user_version", [], |r| r.get(0)).unwrap();
        let mut stmt = native.prepare("SELECT type, name, tbl_name, sql FROM main.sqlite_schema ORDER BY type, name").unwrap();
        let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        // On failure also prove the exact durable baseline was not changed.
        let (actual_table, actual_ddl, actual_projection, actual_expected) = if applied {
            assert_eq!(version, 2);
            (table, ddl, projection, expected)
        } else {
            assert_eq!(version, 1);
            ("records", "CREATE TABLE records(id INTEGER PRIMARY KEY, label TEXT NOT NULL, obsolete INTEGER)", "SELECT id, label, obsolete FROM main.records ORDER BY id", vec![(1, "alpha".to_owned(), Some(10)), (2, "beta".to_owned(), Some(20))])
        };
        assert_eq!(schema, vec![("table".to_owned(), actual_table.to_owned(), actual_table.to_owned(), actual_ddl.to_owned())]);
        let mut stmt = native.prepare(actual_projection).unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows, actual_expected);
    })).await.unwrap().unwrap();
    // A denied normal main ALTER is a functional failure, not an accepted outcome.
    assert!(result.is_ok(), "normal main ALTER must succeed: {sql}; result: {result:?}");
}

#[tokio::test]
async fn main_alter_add_column_preserves_rows_and_advances_version() {
    assert_main_alter(
        "ALTER TABLE main.records ADD COLUMN score INTEGER NOT NULL DEFAULT 7;",
        "records",
        "CREATE TABLE records(id INTEGER PRIMARY KEY, label TEXT NOT NULL, obsolete INTEGER, score INTEGER NOT NULL DEFAULT 7)",
        "SELECT id, label, score FROM main.records ORDER BY id",
        vec![(1, "alpha".to_owned(), Some(7)), (2, "beta".to_owned(), Some(7))],
    ).await;
}

#[tokio::test]
async fn main_alter_rename_table_preserves_rows_and_advances_version() {
    assert_main_alter(
        "ALTER TABLE main.records RENAME TO renamed_records;",
        "renamed_records",
        "CREATE TABLE \"renamed_records\"(id INTEGER PRIMARY KEY, label TEXT NOT NULL, obsolete INTEGER)",
        "SELECT id, label, obsolete FROM main.renamed_records ORDER BY id",
        vec![(1, "alpha".to_owned(), Some(10)), (2, "beta".to_owned(), Some(20))],
    ).await;
}

#[tokio::test]
async fn main_alter_rename_column_preserves_rows_and_advances_version() {
    assert_main_alter(
        "ALTER TABLE main.records RENAME COLUMN label TO title;",
        "records",
        "CREATE TABLE records(id INTEGER PRIMARY KEY, title TEXT NOT NULL, obsolete INTEGER)",
        "SELECT id, title, obsolete FROM main.records ORDER BY id",
        vec![(1, "alpha".to_owned(), Some(10)), (2, "beta".to_owned(), Some(20))],
    ).await;
}

#[tokio::test]
async fn main_alter_drop_column_preserves_remaining_rows_and_advances_version() {
    assert_main_alter(
        "ALTER TABLE main.records DROP COLUMN obsolete;",
        "records",
        "CREATE TABLE records(id INTEGER PRIMARY KEY, label TEXT NOT NULL)",
        "SELECT id, label, NULL FROM main.records ORDER BY id",
        vec![(1, "alpha".to_owned(), None), (2, "beta".to_owned(), None)],
    ).await;
}

#[tokio::test]
async fn main_trigger_multiple_statements_and_quoted_sql_text_persist() {
    use std::time::Duration;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    const SETUP: &str = r#"CREATE TABLE "BEGIN; records"(id INTEGER PRIMARY KEY, "COMMIT" TEXT NOT NULL);
CREATE TABLE audit(id INTEGER PRIMARY KEY, message TEXT NOT NULL);
CREATE TABLE totals(id INTEGER PRIMARY KEY, count INTEGER NOT NULL);
INSERT INTO totals VALUES(1, 0);"#;
    const TRIGGER: &str = r#"CREATE TRIGGER "ROLLBACK; audit" AFTER INSERT ON "BEGIN; records"
BEGIN
    INSERT INTO audit VALUES(NEW.id, NEW."COMMIT");
    UPDATE totals SET count = count + 1 WHERE id = 1;
END"#;
    let second = format!(r#"{TRIGGER};
-- These are ordinary data and identifiers, not transaction control.
INSERT INTO main."BEGIN; records" VALUES(1, 'PRAGMA main.user_version=99; COMMIT;');
INSERT INTO main."BEGIN; records" VALUES(2, 'O''Brien; ATTACH DATABASE; -- ROLLBACK');"#);
    let migrations = [(1, SETUP), (2, second.as_str())];
    tokio::time::timeout(Duration::from_secs(10), async {
        db.migrate(&migrations).await.expect("normal main trigger and quoted text must be accepted");
        db.migrate(&migrations).await.unwrap();
        // Ordinary trusted SQL must no longer be subject to the migration authorizer.
        db.execute_batch("PRAGMA foreign_keys").await.unwrap();
        db.execute_batch(r#"INSERT INTO main."BEGIN; records" VALUES(3, 'SAVEPOINT; RELEASE; DETACH');"#).await.unwrap();
        db.close().await.unwrap();
    }).await.unwrap();
    let path = fixture.0.clone();
    tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || {
        let native = rusqlite::Connection::open(path).unwrap();
        assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 2);
        let mut stmt = native.prepare("SELECT type, name, tbl_name, sql FROM main.sqlite_schema ORDER BY type, name").unwrap();
        let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        let expected_schema = [
            ("table", "BEGIN; records", "BEGIN; records", r#"CREATE TABLE "BEGIN; records"(id INTEGER PRIMARY KEY, "COMMIT" TEXT NOT NULL)"#),
            ("table", "audit", "audit", "CREATE TABLE audit(id INTEGER PRIMARY KEY, message TEXT NOT NULL)"),
            ("table", "totals", "totals", "CREATE TABLE totals(id INTEGER PRIMARY KEY, count INTEGER NOT NULL)"),
            ("trigger", "ROLLBACK; audit", "BEGIN; records", TRIGGER),
        ].map(|(kind, name, table, sql)| (kind.to_owned(), name.to_owned(), table.to_owned(), sql.to_owned()));
        assert_eq!(schema, expected_schema.to_vec());
        let expected = vec![
            (1_i64, "PRAGMA main.user_version=99; COMMIT;".to_owned()),
            (2, "O'Brien; ATTACH DATABASE; -- ROLLBACK".to_owned()),
            (3, "SAVEPOINT; RELEASE; DETACH".to_owned()),
        ];
        for sql in [r#"SELECT id, "COMMIT" FROM main."BEGIN; records" ORDER BY id"#, "SELECT id, message FROM main.audit ORDER BY id"] {
            let mut stmt = native.prepare(sql).unwrap();
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(rows, expected);
        }
        let mut stmt = native.prepare("SELECT id, count FROM main.totals ORDER BY id").unwrap();
        let totals = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(totals, vec![(1, 3)]);
    })).await.unwrap().unwrap();
}

#[tokio::test]
async fn ordinary_batch_recovers_on_same_handle_after_migration_apply_failure() {
    use rquery_orm::SqliteMigrationError;
    use std::time::Duration;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    const BAD_SECOND: &str = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(2); INSERT INTO missing_recovery_fixture VALUES(3);";
    tokio::time::timeout(Duration::from_secs(10), async {
        db.migrate(&[(1, FIRST)]).await.unwrap();
        let error = db.migrate(&[(1, FIRST), (2, BAD_SECOND)]).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(),
            Some(SqliteMigrationError::Apply { version: 2, code: Some(rusqlite::ErrorCode::Unknown) })),
            "expected a normal SQLite missing-table Apply failure: {error:?}");
        // This is the original handle, without reconnecting or retrying migration.
        // PRAGMA and explicit transaction control are ordinary batch operations,
        // but would be rejected by the migration authorizer if it leaked.
        db.execute_batch("PRAGMA foreign_keys; BEGIN IMMEDIATE; INSERT INTO main.records VALUES(3); COMMIT;").await.unwrap();
        db.close().await.unwrap();
    }).await.unwrap();
    let path = fixture.0.clone();
    tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || {
        let native = rusqlite::Connection::open(path).unwrap();
        assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
        let mut stmt = native.prepare("SELECT type, name, tbl_name, sql FROM main.sqlite_schema ORDER BY type, name").unwrap();
        let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(schema, vec![("table".to_owned(), "records".to_owned(), "records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())]);
        let mut stmt = native.prepare("SELECT id FROM main.records ORDER BY id").unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows, vec![1, 3]);
    })).await.unwrap().unwrap();
}

#[tokio::test]
async fn empty_sequence_is_noop_and_invalid_sequence_precedes_sql_execution() {
    use rquery_orm::SqliteMigrationError;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    db.migrate(&[]).await.unwrap();
    for list in [
        vec![(-1, FIRST)],
        vec![(1, FIRST), (3, SECOND)],
        vec![(1, FIRST), (2, SECOND), (2, SECOND)],
    ] {
        let error = db.migrate(&list).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(),
            Some(SqliteMigrationError::InvalidSequence)), "{error:?}");
    }
    db.close().await.unwrap();
    let path = fixture.0.clone();
    tokio::task::spawn_blocking(move || {
        let native = rusqlite::Connection::open(path).unwrap();
        assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 0);
        assert_eq!(native.query_row("SELECT count(*) FROM main.sqlite_schema", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }).await.unwrap();
}

#[tokio::test]
async fn ordinary_batch_prepare_failure_recovers_and_retries_on_same_handle() {
    use rquery_orm::SqliteMigrationError;
    use std::time::Duration;
    let fixture = Fixture::new();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&fixture.0).await.unwrap() else { panic!() };
    const BAD: &str = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO extra VALUES(2); INSERT INTO records VALUES(3); INSERT INTO missing_recovery_fixture VALUES(4);";
    tokio::time::timeout(Duration::from_secs(10), async {
        db.migrate(&[(1, FIRST)]).await.unwrap();
        let error = db.migrate(&[(1, FIRST), (2, BAD)]).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(),
            Some(SqliteMigrationError::Apply { version: 2, code: Some(rusqlite::ErrorCode::Unknown) })));
        assert_ledger_state(&fixture, 1, false).await;
        db.execute_batch("PRAGMA foreign_keys; BEGIN IMMEDIATE; SELECT id FROM main.records; COMMIT;").await.unwrap();
        assert_ledger_state(&fixture, 1, false).await;
        db.migrate(&[(1, FIRST), (2, SECOND)]).await.unwrap();
        assert_ledger_state(&fixture, 2, true).await;
        db.close().await.unwrap();
        assert_ledger_state(&fixture, 2, true).await;
    }).await.unwrap();
}
