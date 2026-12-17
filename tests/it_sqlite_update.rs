use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "UpdateRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Quantity")]
    quantity: i64,
    #[column(name = "Active")]
    active: bool,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}

fn first() -> Record {
    Record { id: 7, name: "First".into(), quantity: 3, active: true, note: Some("original".into()) }
}

fn second() -> Record {
    Record { id: 17, name: "Second".into(), quantity: 9, active: false, note: None }
}

async fn fixture() -> anyhow::Result<GenericRepository<Record>> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Trusted constant setup only. All updates under test use Crud.
    conn.execute_batch("
        CREATE TABLE UpdateRecords (
            Id INTEGER PRIMARY KEY NOT NULL,
            Name TEXT NOT NULL,
            Quantity INTEGER NOT NULL,
            Active INTEGER NOT NULL CHECK (Active IN (0, 1)),
            Note TEXT
        ) WITHOUT ROWID;
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);
        CREATE TRIGGER preserve_key BEFORE UPDATE OF Id ON UpdateRecords
        BEGIN SELECT RAISE(ABORT, 'key must not be assigned'); END;
    ").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_update_changes_only_matching_row_and_never_assigns_key() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let changed = Record { id: 7, name: "O'Connor".into(), quantity: 9_000_000_001,
        active: false, note: None };
    repo.update_async(&changed).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, Some(changed));
    assert_eq!(repo.get_by_key_async(SqlParam::I32(17)).await?, Some(second()));
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), vec![7, 17]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let missing = Record { id: 99, name: "Missing".into(), quantity: 12,
        active: true, note: Some("new".into()) };
    repo.update_async(&missing).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(99)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_same_values_is_successful() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.update_async(&first()).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords")]
struct LegacyRecord {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct KeylessRecord {
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct IdentityRecord {
    #[key(name = "Id", is_identity = true)]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct OmittedKey {
    #[key(name = "Id", ignore_in_update)]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct KeyOnly {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct IgnoredKey {
    #[key(name = "Id")]
    #[column(ignore)]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[tokio::test]
async fn sqlite_update_rejects_unsupported_metadata_and_empty_set() -> anyhow::Result<()> {
    use rquery_orm::SqliteUpdateError;
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT, Quantity INTEGER, Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original');").await?;
    let repo = GenericRepository::<LegacyRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&LegacyRecord { id: 7, name: "Changed".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::MappingNotEnabled)));
    let repo = GenericRepository::<KeylessRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&KeylessRecord { name: "Changed".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::ExplicitKeyRequired)));
    let repo = GenericRepository::<IdentityRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&IdentityRecord { id: 7, name: "Changed".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::ExplicitKeyRequired)));
    let repo = GenericRepository::<OmittedKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&OmittedKey { id: 7, name: "Changed".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::ExplicitKeyRequired)));
    let repo = GenericRepository::<IgnoredKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&IgnoredKey { id: 7, name: "Changed".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::MissingKeyValue)));
    let repo = GenericRepository::<KeyOnly>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&KeyOnly { id: 7 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::NoUpdateColumns)));
    assert_eq!(GenericRepository::<Record>::new(db).Select().to_list_async().await?, vec![first()]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "UpdateRecords", sqlite)]
struct ExcludedRecord {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Quantity", ignore_in_update)]
    quantity: i64,
    #[column(name = "Note", ignore, allow_null)]
    note: Option<String>,
}

#[tokio::test]
async fn sqlite_update_honors_exclusions() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT, Quantity INTEGER, Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original');").await?;
    let repo = GenericRepository::<ExcludedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    repo.update_async(&ExcludedRecord { id: 7, name: "Changed".into(), quantity: 99, note: None }).await?;
    let expected = Record { name: "Changed".into(), ..first() };
    assert_eq!(GenericRepository::<Record>::new(db).Select().to_list_async().await?, vec![expected]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_prepare_and_constraint_errors_are_redacted() -> anyhow::Result<()> {
    use rquery_orm::{SqliteBatchError, SqliteUpdateError};
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let value = Record { name: "Fixture note".into(), quantity: -1, ..first() };
    let error = repo.update_async(&value).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::Prepare)));
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT, Quantity INTEGER CHECK (Quantity > 0), Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original');").await?;
    let error = repo.update_async(&value).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::Execute)));
    assert!(!format!("{error:?}").contains("Fixture note"));
    assert_eq!(repo.Select().to_list_async().await?, vec![first()]);
    repo.update_async(&first()).await?;
    conn.close().await?;
    let error = repo.update_async(&first()).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    Ok(())
}
