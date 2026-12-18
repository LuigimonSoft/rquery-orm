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
