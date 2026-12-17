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

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Numbers", sqlite)]
struct QualifiedInt {
    #[key(name = "Id")]
    id: std::primitive::i32,
}

type IntegerAlias = i32;

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Numbers", sqlite)]
struct AliasedInt {
    #[key(name = "Id")]
    id: IntegerAlias,
}

#[tokio::test]
async fn sqlite_dictionary_recognizes_qualified_and_aliased_integer_keys() -> anyhow::Result<()> {
    let repo = GenericRepository::<QualifiedInt>::new(fixture().await?);
    let rows = repo.Select().ToDictionaryKeyIntAsync().await?;
    assert_eq!(rows.get(&1), Some(&QualifiedInt { id: 1 }));
    assert!(repo.Select().Top(0).ToDictionaryKeyIntAsync().await?.is_empty());
    let repo = GenericRepository::<AliasedInt>::new(fixture().await?);
    let rows = repo.Select().ToDictionaryKeyIntAsync().await?;
    assert_eq!(rows.get(&2), Some(&AliasedInt { id: 2 }));
    assert!(repo.Select().Top(0).ToDictionaryKeyIntAsync().await?.is_empty());
    Ok(())
}

// Deliberately manual named mapping: no derive-generated dictionary hooks.
#[derive(Debug, PartialEq)]
struct ManualKey {
    id: i32,
}
impl Entity for ManualKey {
    fn table() -> &'static rquery_orm::TableMeta { Number::table() }
}
impl rquery_orm::FromRowNamed for ManualKey {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
    fn from_row_sqlite(row: &rquery_orm::SqliteRow<'_, '_>) -> anyhow::Result<Self> {
        Ok(Self { id: row.get("Id")? })
    }
    fn sqlite_dictionary_key_kind() -> Option<rquery_orm::DictionaryKeyKind> {
        Some(rquery_orm::DictionaryKeyKind::Int)
    }
    fn sqlite_dictionary_key(&self) -> Option<rquery_orm::DictionaryKey> {
        match self.id {
            1 => Some(rquery_orm::DictionaryKey::Int(self.id)),
            2 => None,
            _ => Some(rquery_orm::DictionaryKey::String("private-manual-key".into())),
        }
    }
}

#[tokio::test]
async fn sqlite_dictionary_manual_hooks_validate_extraction_and_empty() -> anyhow::Result<()> {
    use rquery_orm::{Query, SqlDialect};
    use std::sync::Arc;
    let db = Arc::new(fixture().await?);
    let query = || Query::<ManualKey>::with_dialect("Numbers", SqlDialect::Sqlite).with_db(db.clone());
    let rows = query().Where(col!("Id").eq(Expr::Param(SqlParam::I32(1))))
        .ToDictionaryKeyIntAsync().await?;
    assert_eq!(rows.get(&1), Some(&ManualKey { id: 1 }));
    for id in [2, 3] {
        let error = query().Where(col!("Id").eq(Expr::Param(SqlParam::I32(id))))
            .ToDictionaryKeyIntAsync().await.unwrap_err();
        assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::KeyExtraction)));
        assert!(!format!("{error:?}").contains("private-manual-key"));
    }
    assert!(query().Top(0).ToDictionaryKeyIntAsync().await?.is_empty());
    Ok(())
}

#[derive(Debug)]
struct LegacyManual;
impl Entity for LegacyManual {
    fn table() -> &'static rquery_orm::TableMeta { Number::table() }
}
impl rquery_orm::FromRowNamed for LegacyManual {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { Ok(Self) }
}

#[derive(Entity, Debug)]
#[table(name = "Numbers", sqlite)]
struct WideKey {
    #[key(name = "Id")]
    id: i64,
}

#[tokio::test]
async fn sqlite_dictionary_validates_configuration_before_empty_results() -> anyhow::Result<()> {
    use rquery_orm::{Query, SqlDialect, SqliteQueryError};
    use std::sync::Arc;
    let db = Arc::new(fixture().await?);
    let error = Query::<LegacyManual>::with_dialect("Numbers", SqlDialect::Sqlite)
        .with_db(db.clone()).Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::MappingNotEnabled)));
    let error = Query::<WideKey>::with_dialect("Numbers", SqlDialect::Sqlite)
        .with_db(db.clone()).Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::KeyType)));
    let error = Query::<Number>::with_dialect("Numbers", SqlDialect::Sqlite)
        .Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(error.to_string().contains("database reference not set"));
    for kind in [JoinType::Right, JoinType::Full] {
        let error = Query::<Number>::with_dialect("Numbers", SqlDialect::Sqlite)
            .with_db(db.clone()).Join(kind, "Copies", col!("Numbers.Id").eq(col!("Copies.NumberId")))
            .Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
        assert!(matches!(error.downcast_ref::<QueryBuildError>(), Some(QueryBuildError::UnsupportedJoin)));
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_propagates_invalid_key_mapping() -> anyhow::Result<()> {
    use rusqlite::types::Type;
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO Numbers VALUES (NULL, 'null-key'), (2147483648, 'overflow-key'), ('secret-wrong-type', 'wrong-type');
        INSERT INTO Guids VALUES ('secret-invalid-uuid', 'invalid-uuid');").await?;
    let repo = GenericRepository::<Number>::new(DatabaseRef::Sqlite(conn.clone()));
    for label in ["null-key", "overflow-key", "wrong-type"] {
        let error = repo.Select().Where(condition!(Number::label == label)).ToDictionaryKeyIntAsync().await.unwrap_err();
        let mapping = error.downcast_ref::<SqliteMappingError>().expect("typed key mapping error");
        match (label, mapping) {
            ("null-key", SqliteMappingError::UnexpectedNull { column, .. }) |
            ("overflow-key", SqliteMappingError::InvalidValue { column, .. }) |
            ("wrong-type", SqliteMappingError::TypeMismatch { column, actual: Type::Text, .. }) => assert_eq!(column, "Id"),
            _ => panic!("unexpected key mapping error: {mapping}"),
        }
        assert!(!format!("{error:?}").contains("secret-wrong-type"));
    }
    let repo = GenericRepository::<GuidKey>::new(db);
    let error = repo.Select().Where(condition!(GuidKey::label == "invalid-uuid")).ToDictionaryKeyGuidAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(), Some(SqliteMappingError::InvalidValue { column, .. }) if column == "Id"));
    assert!(!format!("{error:?}").contains("secret-invalid-uuid"));
    Ok(())
}

#[tokio::test]
async fn sqlite_dictionary_text_equality_and_limit_before_duplicate_detection() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO Texts VALUES ('ALPHA', 'upper');").await?;
    let texts = GenericRepository::<TextKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let rows = texts.Select().ToDictionaryKeyStringAsync().await?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows["alpha"].label, "first");
    assert_eq!(rows["ALPHA"].label, "upper");
    conn.execute_batch("INSERT INTO Texts VALUES ('alpha', 'duplicate');").await?;
    let error = texts.Select().ToDictionaryKeyStringAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::DuplicateKey)));
    assert!(!format!("{error:?}").contains("alpha"));
    let numbers = GenericRepository::<Number>::new(db);
    let query = || numbers.Select().Join(JoinType::Inner, "Copies C", col!("Numbers.Id").eq(col!("C.NumberId")))
        .OrderBy("Numbers.Id");
    let rows = query().Top(1).ToDictionaryKeyIntAsync().await?;
    assert_eq!(rows.len(), 1);
    assert!(rows.contains_key(&1));
    let error = query().ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DictionaryError>(), Some(DictionaryError::DuplicateKey)));
    Ok(())
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_mssql_int_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Mssql)
        .ToDictionaryKeyIntAsync().await;
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_mssql_guid_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Mssql)
        .ToDictionaryKeyGuidAsync().await;
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_mssql_string_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Mssql)
        .ToDictionaryKeyStringAsync().await;
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_postgres_int_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Postgres)
        .ToDictionaryKeyIntAsync().await;
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_postgres_guid_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Postgres)
        .ToDictionaryKeyGuidAsync().await;
}

#[tokio::test]
#[should_panic(expected = "execution not implemented")]
async fn dictionary_legacy_postgres_string_retains_stub() {
    let _ = rquery_orm::Query::<LegacyManual>::with_dialect("Numbers", rquery_orm::SqlDialect::Postgres)
        .ToDictionaryKeyStringAsync().await;
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Texts", sqlite)]
struct QualifiedString {
    #[key(name = "Id")]
    id: std::string::String,
}

type GuidAlias = uuid::Uuid;

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Guids", sqlite)]
struct AliasedGuid {
    #[key(name = "Id")]
    id: GuidAlias,
}

#[tokio::test]
async fn sqlite_dictionary_recognizes_qualified_string_and_aliased_uuid() -> anyhow::Result<()> {
    let repo = GenericRepository::<QualifiedString>::new(fixture().await?);
    let rows = repo.Select().ToDictionaryKeyStringAsync().await?;
    assert_eq!(rows.get("alpha"), Some(&QualifiedString { id: "alpha".into() }));
    assert!(repo.Select().Top(0).ToDictionaryKeyStringAsync().await?.is_empty());
    let repo = GenericRepository::<AliasedGuid>::new(fixture().await?);
    let id = uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    let rows = repo.Select().ToDictionaryKeyGuidAsync().await?;
    assert_eq!(rows.get(&id), Some(&AliasedGuid { id }));
    assert!(repo.Select().Top(0).ToDictionaryKeyGuidAsync().await?.is_empty());
    Ok(())
}

#[test]
fn unsupported_dictionary_key_helpers_return_none() {
    assert!(rquery_orm::DictionaryKey::kind_of::<i64>().is_none());
    assert!(rquery_orm::DictionaryKey::from_key(&42_i64).is_none());
}
