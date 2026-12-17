use chrono::NaiveDateTime;
use rquery_orm::{condition, connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
use std::path::PathBuf;

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> anyhow::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "rquery-sqlite-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}


#[derive(Entity, Debug, PartialEq)]
#[table(name = "InsertRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Quantity")]
    quantity: i64,
    #[column(name = "Active")]
    active: bool,
    #[column(name = "Stamp")]
    stamp: NaiveDateTime,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}

fn record(id: i32, name: &str, quantity: i64, active: bool, note: Option<&str>) -> Record {
    Record {
        id, name: name.into(), quantity, active,
        stamp: NaiveDateTime::parse_from_str("2025-01-02 03:04:05.123456789", "%Y-%m-%d %H:%M:%S%.f").unwrap(),
        note: note.map(str::to_owned),
    }
}

async fn setup(db: &DatabaseRef) -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(conn) = db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE InsertRecords (
        Id INTEGER NOT NULL PRIMARY KEY,
        Name TEXT NOT NULL,
        Quantity INTEGER NOT NULL,
        Active INTEGER NOT NULL CHECK (Active IN (0, 1)),
        Stamp TEXT NOT NULL,
        Note TEXT
    ) WITHOUT ROWID;").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_explicit_key_round_trips_bound_values() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let repo = GenericRepository::<Record>::new(db);
    let first = record(41, "O'Connor", 9_000_000_001, true, Some("delivery: café"));
    let second = record(17, "Ana", -12, false, None);
    repo.insert_async(&first).await?;
    repo.insert_async(&second).await?;
    let rows = repo.Select().OrderBy("InsertRecords.Id").to_list_async().await?;
    assert_eq!(rows, vec![second, first]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_explicit_key_persists_after_file_reopen() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("records.sqlite");
    let expected = record(73, "María", 25, true, None);
    {
        let db = connect_sqlite(&path).await?;
        setup(&db).await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        let conn = conn.clone();
        let repo = GenericRepository::<Record>::new(db);
        repo.insert_async(&expected).await?;
        conn.close().await?;
    }
    let db = connect_sqlite(&path).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let repo = GenericRepository::<Record>::new(db);
    let actual = repo.Select().Where(condition!(Record::id == 73)).to_single_async().await?;
    assert_eq!(actual, Some(expected));
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_explicit_key_rejects_duplicate_without_overwriting() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let repo = GenericRepository::<Record>::new(db);
    let original = record(12, "Original", 7, true, None);
    repo.insert_async(&original).await?;
    let duplicate = record(12, "Replacement", 99, false, Some("different"));
    let error = repo.insert_async(&duplicate).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::Execute)));
    assert_eq!(repo.Select().to_list_async().await?, vec![original]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "InsertRecords")]
struct LegacyRecord {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "InsertRecords", sqlite)]
struct IdentityRecord {
    #[key(name = "Id", is_identity = true)]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "InsertRecords", sqlite)]
struct KeylessRecord {
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug)]
#[table(name = "InsertRecords", sqlite)]
struct OmittedKey {
    #[key(name = "Id", ignore_in_insert)]
    id: i32,
}

#[tokio::test]
async fn sqlite_insert_rejects_unsupported_metadata_before_writing() -> anyhow::Result<()> {
    use rquery_orm::SqliteInsertError;
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let legacy = GenericRepository::<LegacyRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = legacy.insert_async(&LegacyRecord { id: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::MappingNotEnabled)));
    let identity = GenericRepository::<IdentityRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = identity.insert_async(&IdentityRecord { id: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    let keyless = GenericRepository::<KeylessRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = keyless.insert_async(&KeylessRecord { name: "Ana".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    let omitted = GenericRepository::<OmittedKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = omitted.insert_async(&OmittedKey { id: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    assert!(GenericRepository::<Record>::new(db).Select().to_list_async().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_overrides_schema_replace_policy() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE InsertRecords (Id INTEGER PRIMARY KEY ON CONFLICT REPLACE,
        Name TEXT NOT NULL, Quantity INTEGER NOT NULL, Active INTEGER NOT NULL,
        Stamp TEXT NOT NULL, Note TEXT);").await?;
    let repo = GenericRepository::<Record>::new(db);
    let original = record(4, "Original", 1, true, None);
    repo.insert_async(&original).await?;
    let error = repo.insert_async(&record(4, "Replacement", 2, false, None)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::Execute)));
    assert_eq!(repo.Select().to_list_async().await?, vec![original]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_prepare_and_closed_connection_errors_are_redacted() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let repo = GenericRepository::<Record>::new(db);
    let value = record(1, "private-value", 1, true, None);
    let error = repo.insert_async(&value).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::Prepare)));
    assert!(!format!("{error:?}").contains("private-value"));
    conn.close().await?;
    let error = repo.insert_async(&value).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteBatchError>(), Some(rquery_orm::SqliteBatchError::Unusable)));
    Ok(())
}
