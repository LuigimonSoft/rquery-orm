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
