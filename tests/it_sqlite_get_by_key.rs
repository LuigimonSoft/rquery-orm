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

#[derive(Entity, Debug)]
#[table(name = "Lookup Records", sqlite)]
struct QuotedRecord {
    #[key(name = "Record Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "LookupRecords", sqlite)]
struct MissingKeyColumn {
    #[key(name = "MissingId")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "MissingTable", sqlite)]
struct MissingTable {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "LookupRecords")]
struct LegacyRecord {
    #[key(name = "Id")]
    id: i32,
}

#[tokio::test]
async fn sqlite_lookup_documents_select_identifier_limitation() -> anyhow::Result<()> {
    use rquery_orm::SqliteQueryError;
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Lookup Records" ("Record Id" INTEGER PRIMARY KEY);
        INSERT INTO "Lookup Records" VALUES (7);"#).await?;
    let repo = GenericRepository::<QuotedRecord>::new(db);
    let error = repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::Prepare)));
    Ok(())
}

#[tokio::test]
async fn sqlite_lookup_distinguishes_absence_from_mapping_failures() -> anyhow::Result<()> {
    use rquery_orm::SqliteMappingError;
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE LookupRecords (Id INTEGER PRIMARY KEY, Label);
        INSERT INTO LookupRecords VALUES (7, NULL), (17, 42), (2147483648, 'Large key');").await?;
    let repo = GenericRepository::<Record>::new(db);
    let error = repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::UnexpectedNull { column, .. }) if column == "Label"));
    let error = repo.get_by_key_async(SqlParam::I32(17)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::TypeMismatch { column, .. }) if column == "Label"));
    let error = repo.get_by_key_async(SqlParam::I64(2147483648)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::InvalidValue { column, .. }) if column == "Id"));
    assert!(!format!("{error:?}").contains("2147483648"));
    assert_eq!(repo.get_by_key_async(SqlParam::I32(99)).await?, None);
    Ok(())
}

#[tokio::test]
async fn sqlite_lookup_propagates_prepare_closed_and_opt_in_errors() -> anyhow::Result<()> {
    use rquery_orm::{SqliteBatchError, SqliteQueryError};
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let missing = GenericRepository::<MissingTable>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = missing.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::Prepare)));
    let missing = GenericRepository::<MissingKeyColumn>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = missing.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::Prepare)));
    let legacy = GenericRepository::<LegacyRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = legacy.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::MappingNotEnabled)));
    conn.close().await?;
    let repo = GenericRepository::<Record>::new(db);
    let error = repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "LookupGuids", sqlite)]
struct GuidRecord {
    #[key(name = "Id")]
    id: uuid::Uuid,
}

#[tokio::test]
async fn sqlite_lookup_preserves_affinity_null_and_uuid_equality() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE LookupGuids (Id TEXT PRIMARY KEY COLLATE BINARY) WITHOUT ROWID;
        INSERT INTO LookupGuids VALUES ('12345678-1234-5678-9abc-def012345678');").await?;
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    assert_eq!(repo.get_by_key_async(SqlParam::Text("17".into())).await?,
        Some(Record { id: 17, label: "Second".into() }));
    assert_eq!(repo.get_by_key_async(SqlParam::Null).await?, None);
    let repo = GenericRepository::<GuidRecord>::new(db);
    let id = uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    assert_eq!(repo.get_by_key_async(SqlParam::Uuid(id)).await?, Some(GuidRecord { id }));
    assert_eq!(repo.get_by_key_async(SqlParam::Uuid(uuid::Uuid::nil())).await?, None);
    Ok(())
}

#[tokio::test]
async fn sqlite_lookup_without_unique_constraint_returns_one_unspecified_match() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE LookupRecords (Id INTEGER, Label TEXT);
        INSERT INTO LookupRecords VALUES (7, 'First'), (7, 'Second');").await?;
    let repo = GenericRepository::<Record>::new(db);
    let row = repo.get_by_key_async(SqlParam::I32(7)).await?.expect("one match");
    assert_eq!(row.id, 7);
    assert!(["First", "Second"].contains(&row.label.as_str()));
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "LookupCompositeTexts", sqlite)]
struct CompositeTextRecord {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: String,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_composite_lookup_dsl_matches_all_bound_key_parts() -> anyhow::Result<()> {
    use rquery_orm::query::Expr;
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE LookupCompositeTexts (
        PartA INTEGER NOT NULL, PartB TEXT COLLATE BINARY NOT NULL, Label TEXT NOT NULL,
        PRIMARY KEY (PartA, PartB)) WITHOUT ROWID;
        INSERT INTO LookupCompositeTexts VALUES (7,'A','North'),(7,'O''Connor','Target'),(17,'O''Connor','East');").await?;
    let repo = GenericRepository::<CompositeTextRecord>::new(db);
    let row = |a, b: &str, label: &str| CompositeTextRecord { a, b: b.into(), label: label.into() };
    let lookup = |a, b: &str| repo.Select().Where(
        Expr::Col("LookupCompositeTexts.PartA".into()).eq(Expr::Param(SqlParam::I32(a)))
            .and(Expr::Col("LookupCompositeTexts.PartB".into()).eq(Expr::Param(SqlParam::Text(b.into()))))
    );
    let (sql, params) = lookup(7,"O'Connor").try_to_sql()?;
    assert_eq!(sql,"SELECT * FROM LookupCompositeTexts WHERE (LookupCompositeTexts.PartA = ?1) AND (LookupCompositeTexts.PartB = ?2)");
    assert_eq!(params,vec![SqlParam::I32(7),SqlParam::Text("O'Connor".into())]);
    for (a,b,label) in [(7,"O'Connor","Target"),(7,"A","North"),(17,"O'Connor","East")] {
        assert_eq!(lookup(a,b).to_list_async().await?,vec![row(a,b,label)]);
        assert_eq!(lookup(a,b).to_single_async().await?,Some(row(a,b,label)));
    }
    for (a,b) in [(7,"Missing"),(99,"O'Connor"),(7,"o'connor")] {
        assert!(lookup(a,b).to_list_async().await?.is_empty());
        assert_eq!(lookup(a,b).to_single_async().await?,None);
    }
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err().to_string(),
        "SQLite key lookup requires exactly one primary key");
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,
        vec![row(7,"A","North"),row(7,"O'Connor","Target"),row(17,"O'Connor","East")]);
    Ok(())
}
