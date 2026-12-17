use rquery_orm::{col, condition, connect_sqlite, DatabaseRef, Entity, GenericRepository,
    JoinType, QueryExecutor, DictionaryError, QueryBuildError, SqliteMappingError, SqlParam, Expr};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Numbers", sqlite)]
struct Number {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Texts", sqlite)]
struct TextKey {
    #[key(name = "Id")]
    id: String,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Guids", sqlite)]
struct GuidKey {
    #[key(name = "Id")]
    id: uuid::Uuid,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Pairs", sqlite)]
struct Pair {
    #[key(name = "A")]
    a: i32,
    #[key(name = "B")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Numbers", sqlite)]
struct Keyless {
    #[column(name = "Label")]
    label: String,
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("
        CREATE TABLE Numbers (Id INTEGER, Label TEXT);
        INSERT INTO Numbers VALUES (1, 'one'), (2, 'two'), (3, 'three');
        CREATE TABLE Texts (Id TEXT, Label TEXT);
        INSERT INTO Texts VALUES ('alpha', 'first'), ('O''Connor''; DROP TABLE Texts; --', 'payload');
        CREATE TABLE Guids (Id TEXT, Label TEXT);
        INSERT INTO Guids VALUES ('12345678-1234-5678-9abc-def012345678', 'first'), ('00000000-0000-0000-0000-000000000002', 'second');
        CREATE TABLE Pairs (A INTEGER, B INTEGER, Label TEXT);
        INSERT INTO Pairs VALUES (1, 2, 'pair');
        CREATE TABLE Copies (NumberId INTEGER);
        INSERT INTO Copies VALUES (1), (1), (2);
    ").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_dictionary_int_respects_filter_order_and_limit() -> anyhow::Result<()> {
    let repo = GenericRepository::<Number>::new(fixture().await?);
    let rows = repo.Select().Where(col!("Numbers.Id").gt(Expr::Param(SqlParam::I32(1))))
        .OrderBy("Numbers.Id DESC").Top(1).ToDictionaryKeyIntAsync().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(&3), Some(&Number { id: 3, label: "three".into() }));
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_string_preserves_bound_payload() -> anyhow::Result<()> {
    let repo = GenericRepository::<TextKey>::new(fixture().await?);
    let payload = "O'Connor'; DROP TABLE Texts; --";
    let rows = repo.Select().Where(condition!(TextKey::id == payload)).ToDictionaryKeyStringAsync().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(payload), Some(&TextKey { id: payload.into(), label: "payload".into() }));
    assert_eq!(repo.Select().to_list_async().await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_guid_uses_typed_keys() -> anyhow::Result<()> {
    let repo = GenericRepository::<GuidKey>::new(fixture().await?);
    let first = uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    let second = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002")?;
    let rows = repo.Select().ToDictionaryKeyGuidAsync().await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.get(&first), Some(&GuidKey { id: first, label: "first".into() }));
    assert_eq!(rows.get(&second), Some(&GuidKey { id: second, label: "second".into() }));
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_empty_and_zero_limit() -> anyhow::Result<()> {
    let db = fixture().await?;
    let repo = GenericRepository::<Number>::new(db);
    assert!(repo.Select().Where(condition!(Number::id == 999)).ToDictionaryKeyIntAsync().await?.is_empty());
    assert!(repo.Select().Top(0).ToDictionaryKeyIntAsync().await?.is_empty());
    let repo = GenericRepository::<TextKey>::new(fixture().await?);
    assert!(repo.Select().Top(0).ToDictionaryKeyStringAsync().await?.is_empty());
    let repo = GenericRepository::<GuidKey>::new(fixture().await?);
    assert!(repo.Select().Top(0).ToDictionaryKeyGuidAsync().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_rejects_duplicate_keys_from_join() -> anyhow::Result<()> {
    let repo = GenericRepository::<Number>::new(fixture().await?);
    let error = repo.Select().Join(JoinType::Inner, "Copies C", col!("Numbers.Id").eq(col!("C.NumberId")))
        .ToDictionaryKeyIntAsync().await.unwrap_err();
    // Proposed contract: never silently overwrite a row or expose its key.
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::DuplicateKey)), "{error}");
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_rejects_duplicate_decoded_uuid_keys() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO Guids VALUES ('12345678-1234-5678-9ABC-DEF012345678', 'alternate');").await?;
    let repo = GenericRepository::<GuidKey>::new(db);
    let error = repo.Select().ToDictionaryKeyGuidAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::DuplicateKey)), "{error}");
    assert!(!error.to_string().to_lowercase().contains("12345678"), "{error}");
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_rejects_wrong_key_type_even_when_empty() -> anyhow::Result<()> {
    let repo = GenericRepository::<TextKey>::new(fixture().await?);
    let error = repo.Select().Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::KeyType)), "{error}");
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_rejects_keyless_and_composite_even_when_empty() -> anyhow::Result<()> {
    let repo = GenericRepository::<Keyless>::new(fixture().await?);
    let error = repo.Select().Top(0).ToDictionaryKeyStringAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::KeyCount)), "{error}");
    let repo = GenericRepository::<Pair>::new(fixture().await?);
    let error = repo.Select().Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::KeyCount)), "{error}");
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_propagates_mapping_and_limit_errors() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO Numbers VALUES (4, NULL);").await?;
    let repo = GenericRepository::<Number>::new(db);
    let error = repo.Select().Where(condition!(Number::id == 4)).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::UnexpectedNull { column, .. }) if column == "Label"));
    let error = repo.Select().Top(-1).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<QueryBuildError>(), Some(QueryBuildError::NegativeLimit)));
    Ok(())
}
