use rquery_orm::{connect_sqlite, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "LookupRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "LookupTexts", sqlite)]
struct TextRecord {
    #[key(name = "Code")]
    code: String,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "LookupRecords", sqlite)]
struct KeylessRecord {
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "LookupPairs", sqlite)]
struct CompositeRecord {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else {
        anyhow::bail!("expected SQLite");
    };
    // Constant setup data only: all operations under test are reads.
    conn.execute_batch("
        CREATE TABLE LookupRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO LookupRecords VALUES (7, 'First'), (17, 'Second'), (71, 'Third');
        CREATE TABLE LookupTexts (Code TEXT PRIMARY KEY COLLATE BINARY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO LookupTexts VALUES ('O''Connor', 'Original'), ('o''connor', 'Lowercase');
        CREATE TABLE LookupPairs (PartA INTEGER NOT NULL, PartB INTEGER NOT NULL, Label TEXT NOT NULL,
            PRIMARY KEY (PartA, PartB)) WITHOUT ROWID;
        INSERT INTO LookupPairs VALUES (4, 1, 'North'), (4, 2, 'South');
    ").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_get_by_key_returns_exact_integer_match() -> anyhow::Result<()> {
    let repo = GenericRepository::<Record>::new(fixture().await?);
    let actual = repo.get_by_key_async(SqlParam::I32(17)).await?;
    assert_eq!(actual, Some(Record { id: 17, label: "Second".into() }));
    Ok(())
}

#[tokio::test]
async fn sqlite_get_by_key_returns_none_for_missing_integer_key() -> anyhow::Result<()> {
    let repo = GenericRepository::<Record>::new(fixture().await?);
    assert_eq!(repo.get_by_key_async(SqlParam::I32(99)).await?, None);
    Ok(())
}

#[tokio::test]
async fn sqlite_get_by_key_matches_text_exactly_with_bound_apostrophe() -> anyhow::Result<()> {
    let repo = GenericRepository::<TextRecord>::new(fixture().await?);
    let actual = repo.get_by_key_async(SqlParam::Text("O'Connor".into())).await?;
    assert_eq!(actual, Some(TextRecord { code: "O'Connor".into(), label: "Original".into() }));
    assert_eq!(repo.get_by_key_async(SqlParam::Text("O'CONNOR".into())).await?, None);
    Ok(())
}

#[tokio::test]
async fn sqlite_get_by_key_rejects_keyless_metadata() -> anyhow::Result<()> {
    let repo = GenericRepository::<KeylessRecord>::new(fixture().await?);
    let error = repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert_eq!(error.to_string(), "SQLite key lookup requires exactly one primary key");
    Ok(())
}

#[tokio::test]
async fn sqlite_get_by_key_rejects_composite_metadata_even_for_matching_prefix() -> anyhow::Result<()> {
    let repo = GenericRepository::<CompositeRecord>::new(fixture().await?);
    let error = repo.get_by_key_async(SqlParam::I32(4)).await.unwrap_err();
    assert_eq!(error.to_string(), "SQLite key lookup requires exactly one primary key");
    Ok(())
}

#[tokio::test]
async fn sqlite_get_by_key_rejects_composite_metadata_even_for_missing_prefix() -> anyhow::Result<()> {
    let repo = GenericRepository::<CompositeRecord>::new(fixture().await?);
    let error = repo.get_by_key_async(SqlParam::I32(99)).await.unwrap_err();
    assert_eq!(error.to_string(), "SQLite key lookup requires exactly one primary key");
    Ok(())
}
