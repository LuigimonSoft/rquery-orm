use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam, SqliteInsertError};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "GeneratedRecords", sqlite)]
struct GeneratedRecord {
    #[key(name = "Id", is_identity = true)]
    id: i64,
    #[column(name = "Label")]
    label: String,
    #[column(name = "Quantity")]
    quantity: i64,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "GeneratedRecords", sqlite)]
struct ExplicitRecord {
    #[key(name = "Id")]
    id: i64,
    #[column(name = "Label")]
    label: String,
    #[column(name = "Quantity")]
    quantity: i64,
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Ordinary ROWID table: INTEGER PRIMARY KEY aliases the generated rowid.
    // Seed above i32 range to exercise the full i64 return contract.
    conn.execute_batch("CREATE TABLE GeneratedRecords (
        Id INTEGER PRIMARY KEY,
        Label TEXT NOT NULL UNIQUE,
        Quantity INTEGER NOT NULL CHECK (Quantity > 0)
    );
    INSERT INTO GeneratedRecords VALUES (3000000000, 'Seed', 3);").await?;
    Ok(db)
}

fn seed() -> GeneratedRecord {
    GeneratedRecord { id: 3_000_000_000, label: "Seed".into(), quantity: 3 }
}

#[tokio::test]
async fn sqlite_generated_insert_returns_database_id_for_each_inserted_row() -> anyhow::Result<()> {
    let repo = GenericRepository::<GeneratedRecord>::new(fixture().await?);
    let input = GeneratedRecord { id: -41, label: "O'Connor".into(), quantity: 9 };
    let id: i64 = repo.insert_returning_id_async(&input).await?;
    assert_eq!(id, 3_000_000_001);
    assert_eq!(input.id, -41);
    let first = GeneratedRecord { id, label: "O'Connor".into(), quantity: 9 };
    assert_eq!(repo.get_by_key_async(SqlParam::I64(id)).await?, Some(GeneratedRecord { id, label: "O'Connor".into(), quantity: 9 }));
    let next = repo.insert_returning_id_async(&GeneratedRecord { id: -41, label: "Second".into(), quantity: 12 }).await?;
    assert_eq!(next, 3_000_000_002);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed(), first, GeneratedRecord { id: next, label: "Second".into(), quantity: 12 }]);
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_constraint_failure_never_returns_previous_identity() -> anyhow::Result<()> {
    let repo = GenericRepository::<GeneratedRecord>::new(fixture().await?);
    // Seed INSERT on the same connection establishes an earlier identity.
    let error = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Seed".into(), quantity: 9 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::Execute)), "{error}");
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed()]);
    let id = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Valid".into(), quantity: 9 }).await?;
    assert_eq!(id, 3_000_000_001);
    let error = repo.insert_returning_id_async(&GeneratedRecord { id: -2, label: "Invalid".into(), quantity: 0 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::Execute)), "{error}");
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed(), GeneratedRecord { id, label: "Valid".into(), quantity: 9 }]);
    let next = repo.insert_returning_id_async(&GeneratedRecord { id: -3, label: "Recovery".into(), quantity: 12 }).await?;
    assert_eq!(next, 3_000_000_002);
    assert_eq!(repo.get_by_key_async(SqlParam::I64(next)).await?, Some(GeneratedRecord { id: next, label: "Recovery".into(), quantity: 12 }));
    Ok(())
}

#[tokio::test]
async fn sqlite_explicit_insert_and_original_identity_rejection_remain_unchanged() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let generated = GenericRepository::<GeneratedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let explicit = GenericRepository::<ExplicitRecord>::new(db);
    let row = ExplicitRecord { id: 17, label: "Explicit".into(), quantity: 7 };
    let result: () = explicit.insert_async(&row).await?;
    assert_eq!(result, ());
    let error = generated.insert_async(&GeneratedRecord { id: -1, label: "Not generated here".into(), quantity: 9 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    assert_eq!(explicit.Select().OrderBy("Id").to_list_async().await?, vec![row, ExplicitRecord { id: 3_000_000_000, label: "Seed".into(), quantity: 3 }]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "GeneratedOnly", sqlite)]
struct GeneratedOnly {
    #[key(name = "Id", is_identity = true)]
    id: i64,
}

#[tokio::test]
async fn sqlite_generated_insert_supports_default_values_and_rejects_explicit_metadata() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE GeneratedOnly (Id INTEGER PRIMARY KEY); INSERT INTO GeneratedOnly VALUES (40);").await?;
    let explicit = GenericRepository::<ExplicitRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = explicit.insert_returning_id_async(&ExplicitRecord { id: 17, label: "Explicit".into(), quantity: 7 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::GeneratedKeyRequired)));
    assert_eq!(explicit.Select().to_list_async().await?, vec![ExplicitRecord { id: 3_000_000_000, label: "Seed".into(), quantity: 3 }]);
    let repo = GenericRepository::<GeneratedOnly>::new(db);
    assert_eq!(repo.insert_returning_id_async(&GeneratedOnly { id: -1 }).await?, 41);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?.iter().map(|r| r.id).collect::<Vec<_>>(), vec![40,41]);
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_rejects_non_rowid_key_schema_without_writing() -> anyhow::Result<()> {
    for ddl in [
        "CREATE TABLE GeneratedRecords (Id INTEGER PRIMARY KEY, Label TEXT, Quantity INTEGER) WITHOUT ROWID;",
        "CREATE TABLE GeneratedRecords (Id INTEGER PRIMARY KEY DESC, Label TEXT, Quantity INTEGER);",
        "CREATE TABLE GeneratedRecords (Id INT PRIMARY KEY, Label TEXT, Quantity INTEGER);",
    ] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(ddl).await?;
        let repo = GenericRepository::<GeneratedRecord>::new(db);
        let error = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Ordinary".into(), quantity: 1 }).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::GeneratedKeyRequired)));
        assert!(repo.Select().to_list_async().await?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_trigger_ignore_cannot_return_stale_id() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TRIGGER skip_insert BEFORE INSERT ON GeneratedRecords WHEN NEW.Label='Skip' BEGIN SELECT RAISE(IGNORE); END;").await?;
    let repo = GenericRepository::<GeneratedRecord>::new(db);
    let error = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Skip".into(), quantity: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::AffectedRows)));
    assert_eq!(repo.Select().to_list_async().await?, vec![seed()]);
    assert_eq!(repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Valid".into(), quantity: 1 }).await?, 3_000_000_001);
    Ok(())
}

use rquery_orm::{FromRowNamed, Persistable, PlaceholderStyle, Validatable};

#[derive(Debug)]
struct ManualGenerated {
    supplied: Option<(&'static str, SqlParam)>,
}
impl Entity for ManualGenerated {
    fn table() -> &'static rquery_orm::TableMeta { GeneratedRecord::table() }
}
impl FromRowNamed for ManualGenerated {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for ManualGenerated {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl Persistable for ManualGenerated {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("Label", SqlParam::Text("Ordinary".into())), ("Quantity", SqlParam::I64(1))];
        if let Some((name, value)) = &self.supplied {
            values.push((*name, value.clone()));
        }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

async fn reject_supplied_identity(name: &'static str, value: SqlParam) -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<GeneratedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let repo = GenericRepository::<ManualGenerated>::new(db);
    let result = repo.insert_returning_id_async(&ManualGenerated { supplied: Some((name, value)) }).await;
    // Check the persisted state before examining the result, even if INSERT succeeded.
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![seed()]);
    let error = result.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::GeneratedKeyRequired)));
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_rejects_manual_rowid_alias() -> anyhow::Result<()> {
    reject_supplied_identity("rowid", SqlParam::I64(42)).await
}
#[tokio::test]
async fn sqlite_generated_insert_rejects_manual_underscore_rowid_alias() -> anyhow::Result<()> {
    reject_supplied_identity("_ROWID_", SqlParam::I64(43)).await
}
#[tokio::test]
async fn sqlite_generated_insert_rejects_manual_oid_alias() -> anyhow::Result<()> {
    reject_supplied_identity("oid", SqlParam::I64(44)).await
}
#[tokio::test]
async fn sqlite_generated_insert_rejects_manual_null_identity_alias() -> anyhow::Result<()> {
    reject_supplied_identity("rowid", SqlParam::Null).await
}
#[tokio::test]
async fn sqlite_generated_insert_rejects_manual_named_identity_even_null() -> anyhow::Result<()> {
    reject_supplied_identity("Id", SqlParam::I64(42)).await?;
    reject_supplied_identity("iD", SqlParam::Null).await
}
#[tokio::test]
async fn sqlite_generated_insert_accepts_manual_hook_without_identity() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<GeneratedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let repo = GenericRepository::<ManualGenerated>::new(db);
    let id = repo.insert_returning_id_async(&ManualGenerated { supplied: None }).await?;
    assert_eq!(id, 3_000_000_001);
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![seed(), GeneratedRecord { id, label: "Ordinary".into(), quantity: 1 }]);
    Ok(())
}
