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
const SECOND: &str = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(2);";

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
