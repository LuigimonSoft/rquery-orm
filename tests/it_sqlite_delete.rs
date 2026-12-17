use rquery_orm::{
    connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam,
};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "DeleteRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
    #[column(name = "Quantity")]
    quantity: i64,
}

fn siblings() -> Vec<Record> {
    vec![
        Record { id: 17, label: "Second".into(), quantity: 9 },
        Record { id: 71, label: "Third".into(), quantity: 12 },
    ]
}

fn all_rows() -> Vec<Record> {
    let mut rows = vec![Record { id: 7, label: "First".into(), quantity: 3 }];
    rows.extend(siblings());
    rows
}

async fn fixture() -> anyhow::Result<GenericRepository<Record>> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Constant fixture setup only; all tested deletes use Crud.
    conn.execute_batch("
        CREATE TABLE DeleteRecords (
            Id INTEGER NOT NULL PRIMARY KEY,
            Label TEXT NOT NULL,
            Quantity INTEGER NOT NULL
        ) WITHOUT ROWID;
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
    ").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_delete_by_key_removes_only_target_row() -> anyhow::Result<()> {
    let repo = fixture().await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_key_async(SqlParam::I32(99)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_repeated_delete_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "DeleteTexts", sqlite)]
struct TextRecord {
    #[key(name = "Code")]
    code: String,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_by_key_matches_text_with_apostrophe_exactly() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("
        CREATE TABLE DeleteTexts (Code TEXT PRIMARY KEY COLLATE BINARY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO DeleteTexts VALUES ('O''Connor', 'Target'), ('o''connor', 'Sibling'), ('Other', 'Other row');
    ").await?;
    let repo = GenericRepository::<TextRecord>::new(db);
    repo.delete_by_key_async(SqlParam::Text("O'Connor".into())).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::Text("O'Connor".into())).await?, None);
    assert_eq!(repo.Select().OrderBy("Code").to_list_async().await?, vec![
        TextRecord { code: "Other".into(), label: "Other row".into() },
        TextRecord { code: "o'connor".into(), label: "Sibling".into() },
    ]);
    Ok(())
}

use rquery_orm::{SqliteBatchError, SqliteDeleteError};

#[derive(Entity, Debug)]
#[table(name = "DeleteRecords")]
struct LegacyRecord {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "DeleteRecords", sqlite)]
struct KeylessRecord {
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "DeleteRecords", sqlite)]
struct IdentityRecord {
    #[key(name = "Id", is_identity = true)]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "DeleteRecords", sqlite)]
struct CompositeRecord {
    #[key(name = "Id")]
    id: i32,
    #[key(name = "Quantity")]
    quantity: i64,
}

#[tokio::test]
async fn sqlite_delete_by_key_rejects_unsupported_metadata_and_null() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($ty:ty, $param:expr, $variant:ident) => {{
            let repo = GenericRepository::<$ty>::new(DatabaseRef::Sqlite(conn.clone()));
            let error = repo.delete_by_key_async($param).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::$variant)));
            assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
        }};
    }
    reject!(LegacyRecord, SqlParam::I32(7), MappingNotEnabled);
    reject!(KeylessRecord, SqlParam::I32(7), ExplicitKeyRequired);
    reject!(IdentityRecord, SqlParam::I32(7), ExplicitKeyRequired);
    reject!(CompositeRecord, SqlParam::I32(7), ExplicitKeyRequired);
    reject!(Record, SqlParam::Null, MissingKeyValue);
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_prepare_fk_and_closed_errors_are_redacted() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.delete_by_key_async(SqlParam::Text("fixture value".into())).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::Prepare)));
    assert_eq!(error.to_string(), "SQLite DELETE preparation failed");
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
        CREATE TABLE Children (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES DeleteRecords(Id));
        INSERT INTO Children VALUES (1, 7);").await?;
    let error = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::Execute)));
    assert_eq!(error.to_string(), "SQLite DELETE execution failed");
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    repo.delete_by_key_async(SqlParam::I32(17)).await?;
    let mut expected = all_rows();
    expected.remove(1);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, expected);
    conn.close().await?;
    let error = repo.delete_by_key_async(SqlParam::I32(71)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_nonunique_schema_reports_count_after_deletion() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (7, 'Other', 4), (17, 'Second', 9), (71, 'Third', 12);").await?;
    let repo = GenericRepository::<Record>::new(db);
    let error = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::AffectedRows)));
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}
