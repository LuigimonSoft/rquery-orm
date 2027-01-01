#[path = "support/err_01a.rs"]
mod err_01a;

use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteRecords", sqlite)]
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
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER PRIMARY KEY NOT NULL, Label TEXT NOT NULL, Quantity INTEGER NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_delete_entity_uses_key_only_and_preserves_siblings() -> anyhow::Result<()> {
    let repo = fixture().await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    let target = Record { id: 7, label: "Old label".into(), quantity: 42 };
    repo.delete_by_entity_async(&target).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_entity_async(&Record { id: 99, label: "Missing".into(), quantity: 12 }).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_repeated_delete_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let target = Record { id: 7, label: "First".into(), quantity: 3 };
    for _ in 0..2 {
        repo.delete_by_entity_async(&target).await?;
        assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    }
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteTexts", sqlite)]
struct TextRecord {
    #[key(name = "Code")]
    code: std::string::String,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_entity_text_key_respects_binary_equality() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteTexts (Code TEXT PRIMARY KEY COLLATE BINARY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteTexts VALUES ('O''Connor', 'Target'), ('o''connor', 'Sibling');").await?;
    let repo = GenericRepository::<TextRecord>::new(db);
    for code in ["O'Connor", "O'Connor", "Missing"] {
        repo.delete_by_entity_async(&TextRecord { code: code.into(), label: "Old label".into() }).await?;
        assert_eq!(repo.Select().to_list_async().await?, vec![TextRecord { code: "o'connor".into(), label: "Sibling".into() }]);
    }
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteGuids", sqlite)]
struct GuidRecord {
    #[key(name = "Id")]
    id: uuid::Uuid,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_entity_uuid_key_preserves_sibling() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteGuids (Id TEXT PRIMARY KEY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteGuids VALUES ('12345678-1234-5678-9abc-def012345678', 'Target'), ('00000000-0000-0000-0000-000000000002', 'Sibling');").await?;
    let repo = GenericRepository::<GuidRecord>::new(db);
    for id in ["12345678-1234-5678-9abc-def012345678", "12345678-1234-5678-9abc-def012345678", "00000000-0000-0000-0000-000000000099"] {
        repo.delete_by_entity_async(&GuidRecord { id: uuid::Uuid::parse_str(id)?, label: "Old label".into() }).await?;
        assert_eq!(repo.Select().to_list_async().await?, vec![GuidRecord { id: uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002")?, label: "Sibling".into() }]);
    }
    Ok(())
}

use rquery_orm::{SqliteDeleteError, FromRowNamed, Persistable, PlaceholderStyle, Validatable};

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords")]
struct LegacyRecord {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct Keyless {
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct Composite {
    #[key(name = "Id")]
    id: i32,
    #[key(name = "Quantity")]
    quantity: i64,
}

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct Identity {
    #[key(name = "Id", is_identity = true)]
    id: i32,
}

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct WideKey {
    #[key(name = "Id")]
    id: i64,
}

#[derive(Debug)]
struct Manual;
impl Entity for Manual {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl FromRowNamed for Manual {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for Manual {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl Persistable for Manual {
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

#[tokio::test]
async fn sqlite_delete_entity_rejects_unsupported_metadata_and_missing_extraction() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($ty:ty, $entity:expr, $variant:ident) => {{
            let repo = GenericRepository::<$ty>::new(DatabaseRef::Sqlite(conn.clone()));
            let error = repo.delete_by_entity_async(&$entity).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::$variant)));
            assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
        }};
    }
    reject!(LegacyRecord, LegacyRecord { id: 7 }, MappingNotEnabled);
    reject!(Keyless, Keyless { label: "First".into() }, ExplicitKeyRequired);
    reject!(Identity, Identity { id: 7 }, ExplicitKeyRequired);
    reject!(WideKey, WideKey { id: 7 }, MissingKeyValue);
    reject!(Manual, Manual, MissingKeyValue);
    Ok(())
}

use rquery_orm::{DictionaryKey, DictionaryKeyKind, SqliteBatchError};

#[derive(Debug)]
struct ManualKey<const MODE: u8>;
impl<const MODE: u8> Entity for ManualKey<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl<const MODE: u8> FromRowNamed for ManualKey<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
    fn sqlite_dictionary_key_kind() -> Option<DictionaryKeyKind> {
        if MODE == 2 { None } else { Some(DictionaryKeyKind::Int) }
    }
    fn sqlite_dictionary_key(&self) -> Option<DictionaryKey> {
        if MODE == 1 { Some(DictionaryKey::String("fixture key".into())) }
        else { Some(DictionaryKey::Int(7)) }
    }
}
impl<const MODE: u8> Validatable for ManualKey<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { panic!("not used") }
}
impl<const MODE: u8> Persistable for ManualKey<MODE> {
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

async fn standard_db() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_delete_entity_manual_extraction_requires_consistent_kind() -> anyhow::Result<()> {
    let db = standard_db().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let mismatch = GenericRepository::<ManualKey<1>>::new(DatabaseRef::Sqlite(conn.clone()));
    let absent = GenericRepository::<ManualKey<2>>::new(DatabaseRef::Sqlite(conn.clone()));
    for error in [
        mismatch.delete_by_entity_async(&ManualKey::<1>).await.unwrap_err(),
        absent.delete_by_entity_async(&ManualKey::<2>).await.unwrap_err(),
    ] {
        assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::MissingKeyValue)));
        assert_eq!(error.to_string(), "SQLite DELETE requires a non-NULL bound key");
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
    }
    GenericRepository::<ManualKey<0>>::new(db).delete_by_entity_async(&ManualKey::<0>).await?;
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

type IntAlias = i32;
type GuidAlias = uuid::Uuid;

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct InsertExcluded {
    #[key(name = "Id", ignore_in_insert)]
    id: IntAlias,
    #[column(name = "Label", ignore_in_delete)]
    label: String,
}
#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct UpdateExcluded {
    #[key(name = "Id", ignore_in_update)]
    id: i32,
}
#[derive(Entity, Debug)]
#[table(name = "EntityDeleteRecords", sqlite)]
struct OptionalKey {
    #[key(name = "Id")]
    id: Option<i32>,
}

#[tokio::test]
async fn sqlite_delete_entity_flags_and_optional_key() -> anyhow::Result<()> {
    let db = standard_db().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let excluded = GenericRepository::<UpdateExcluded>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = excluded.delete_by_entity_async(&UpdateExcluded { id: 7 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::ExplicitKeyRequired)));
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
    let optional = GenericRepository::<OptionalKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = optional.delete_by_entity_async(&OptionalKey { id: Some(7) }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::MissingKeyValue)));
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
    GenericRepository::<InsertExcluded>::new(db).delete_by_entity_async(&InsertExcluded { id: 7, label: "stale".into() }).await?;
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, siblings());
    excluded.delete_by_key_async(SqlParam::I32(17)).await?;
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![Record { id: 71, label: "Third".into(), quantity: 12 }]);
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_delegates_prepare_fk_and_closed_errors() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let target = Record { id: 7, label: "stale".into(), quantity: 0 };
    let error = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::Prepare)));
    assert_eq!(error.to_string(), "SQLite DELETE preparation failed");
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
        CREATE TABLE Children (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES EntityDeleteRecords(Id));
        INSERT INTO Children VALUES (1, 7);").await?;
    let constraint = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=1)); INSERT INTO Verified SELECT COUNT(*) FROM Children WHERE Id=1 AND ParentId=7; INSERT INTO Verified SELECT COUNT(*) FROM Children;").await?;
    repo.delete_by_entity_async(&Record { id: 17, label: "stale".into(), quantity: 0 }).await?;
    let mut expected = all_rows(); expected.remove(1);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, expected);
    conn.close().await?;
    let error = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    err_01a::assert_classified::<SqliteDeleteError>(&constraint, "SQLite DELETE constraint violation", &["EntityDeleteRecords", "DELETE FROM", "FOREIGN KEY constraint failed"]);
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_nonunique_and_trigger_semantics() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (7, 'Other', 4), (17, 'Second', 9), (71, 'Third', 12);").await?;
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.delete_by_entity_async(&Record { id: 7, label: "stale".into(), quantity: 0 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::AffectedRows)));
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    conn.execute_batch("CREATE TRIGGER skip_delete BEFORE DELETE ON EntityDeleteRecords WHEN OLD.Id=17 BEGIN SELECT RAISE(IGNORE); END;").await?;
    for _ in 0..2 {
        repo.delete_by_entity_async(&Record { id: 17, label: "stale".into(), quantity: 0 }).await?;
        assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    }
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteGuids", sqlite)]
struct GuidAliasRecord {
    #[key(name = "Id")]
    id: GuidAlias,
}

#[tokio::test]
async fn sqlite_delete_entity_uuid_noncanonical_storage_is_not_normalized() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteGuids (Id TEXT PRIMARY KEY COLLATE BINARY) WITHOUT ROWID;
        INSERT INTO EntityDeleteGuids VALUES ('12345678-1234-5678-9ABC-DEF012345678'), ('00000000-0000-0000-0000-000000000002');").await?;
    let conn = conn.clone();
    let repo = GenericRepository::<GuidAliasRecord>::new(db);
    for _ in 0..2 {
        repo.delete_by_entity_async(&GuidAliasRecord { id: uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")? }).await?;
    }
    conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=2));
        INSERT INTO Verified SELECT COUNT(*) FROM EntityDeleteGuids WHERE Id IN ('12345678-1234-5678-9ABC-DEF012345678','00000000-0000-0000-0000-000000000002');
        INSERT INTO Verified SELECT COUNT(*) FROM EntityDeleteGuids;").await?;
    repo.delete_by_entity_async(&GuidAliasRecord { id: uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002")? }).await?;
    assert_eq!(repo.Select().to_list_async().await?.len(), 1);
    Ok(())
}

#[test]
fn legacy_entity_delete_builder_preserves_both_key_components() {
    for (style, a, b) in [(PlaceholderStyle::AtP, "@P1", "@P2"), (PlaceholderStyle::Dollar, "$1", "$2")] {
        let (sql, params) = Record { id: 7, label: "stale".into(), quantity: 0 }.build_delete(style);
        assert_eq!(sql, format!("DELETE FROM EntityDeleteRecords WHERE Id = {a}"));
        assert_eq!(params, vec![SqlParam::I32(7)]);
        let (sql, params) = Composite { id: 7, quantity: 3 }.build_delete(style);
        assert_eq!(sql, format!("DELETE FROM EntityDeleteRecords WHERE Id = {a} AND Quantity = {b}"));
        assert_eq!(params, vec![SqlParam::I32(7), SqlParam::I64(3)]);
    }
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "CompositeEntityDeleteRecords", sqlite)]
struct CompositeDeleteRecord {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: String,
    #[column(name = "Label")]
    label: String,
}

fn composite_row(a: i32, b: &str, label: &str) -> CompositeDeleteRecord {
    CompositeDeleteRecord { a, b: b.into(), label: label.into() }
}

#[tokio::test]
async fn sqlite_delete_entity_composite_targets_only_full_key() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeEntityDeleteRecords (
        PartA INTEGER NOT NULL, PartB TEXT COLLATE BINARY NOT NULL, Label TEXT NOT NULL,
        PRIMARY KEY (PartA, PartB)) WITHOUT ROWID;
        INSERT INTO CompositeEntityDeleteRecords VALUES (7,'A','North'),(7,'O''Connor','Target'),(17,'O''Connor','East');").await?;
    let repo = GenericRepository::<CompositeDeleteRecord>::new(db);
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,
        vec![composite_row(7,"A","North"),composite_row(7,"O'Connor","Target"),composite_row(17,"O'Connor","East")]);
    let target = composite_row(7,"O'Connor","Stale label");
    let _: () = repo.delete_by_entity_async(&target).await?;
    let expected = || vec![composite_row(7,"A","North"),composite_row(17,"O'Connor","East")];
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    for missing in [target,composite_row(7,"Missing","Stale"),composite_row(99,"O'Connor","Stale")] {
        let _: () = repo.delete_by_entity_async(&missing).await?;
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    }
    Ok(())
}

#[derive(Debug)]
struct CompositeDeleteManual<const MODE: u8>;
impl<const MODE: u8> Entity for CompositeDeleteManual<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { CompositeDeleteRecord::table() }
}
impl<const MODE: u8> FromRowNamed for CompositeDeleteManual<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { MODE != 7 }
}
impl<const MODE: u8> Validatable for CompositeDeleteManual<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { panic!("DELETE must not validate") }
}
impl<const MODE: u8> Persistable for CompositeDeleteManual<MODE> {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        if MODE == 6 { return None; }
        if MODE == 7 { panic!("not opted in"); }
        let mut values = vec![("partb",SqlParam::Text("B".into())),("Label",SqlParam::Null),("PARTA",SqlParam::I32(7))];
        match MODE {
            1 => { values.remove(0); }
            2 => { values.remove(2); }
            3 => values[0].1 = SqlParam::Null,
            4 => values[2].1 = SqlParam::Null,
            5 => values.push(("PartB",SqlParam::Text("A".into()))),
            8 => values.push(("LABEL",SqlParam::Text("ignored duplicate".into()))),
            9 => { values.remove(1); },
            _ => {}
        }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

async fn composite_delete_db() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeEntityDeleteRecords(PartA INTEGER NOT NULL, PartB TEXT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY(PartA,PartB)) WITHOUT ROWID;
        INSERT INTO CompositeEntityDeleteRecords VALUES (7,'A','North'),(7,'B','South'),(17,'B','East');").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_delete_entity_composite_manual_requires_every_key_part() -> anyhow::Result<()> {
    let db = composite_delete_db().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeDeleteRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($mode:literal,$variant:ident,$message:literal) => {{
            let error = GenericRepository::<CompositeDeleteManual<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).delete_by_entity_async(&CompositeDeleteManual::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::$variant)));
            assert_eq!(error.to_string(),$message);
            assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")]);
        }}
    }
    reject!(1,MissingKeyValue,"SQLite DELETE requires a non-NULL bound key");
    reject!(2,MissingKeyValue,"SQLite DELETE requires a non-NULL bound key");
    reject!(3,MissingKeyValue,"SQLite DELETE requires a non-NULL bound key");
    reject!(4,MissingKeyValue,"SQLite DELETE requires a non-NULL bound key");
    reject!(5,MissingKeyValue,"SQLite DELETE requires a non-NULL bound key");
    reject!(6,MappingNotEnabled,"SQLite entity DELETE mapping is not enabled");
    reject!(7,MappingNotEnabled,"SQLite entity DELETE mapping is not enabled");
    GenericRepository::<CompositeDeleteManual<0>>::new(db).delete_by_entity_async(&CompositeDeleteManual::<0>).await?;
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(17,"B","East")]);
    Ok(())
}

#[derive(Debug)]
struct CompositeDeleteMetadata<const MODE: u8>;
impl<const MODE: u8> Entity for CompositeDeleteMetadata<MODE> {
    fn table() -> &'static rquery_orm::TableMeta {
        const fn key(column: &'static str, identity: bool, excluded: bool) -> rquery_orm::KeyMeta {
            rquery_orm::KeyMeta { column,is_identity:identity,ignore_in_update:excluded,ignore_in_insert:false }
        }
        const fn table(keys: &'static [rquery_orm::KeyMeta]) -> rquery_orm::TableMeta {
            rquery_orm::TableMeta {name:"CompositeEntityDeleteRecords",schema:None,columns:&[],relations:&[],keys}
        }
        static DUP: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("parta",false,false)]);
        static EXACT: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartA",false,false)]);
        static ID: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartB",true,false)]);
        static EX: rquery_orm::TableMeta = table(&[key("PartA",true,false),key("PartB",false,false)]);
        static IGNORE: rquery_orm::TableMeta = table(&[key("PartA",false,true),key("PartB",false,false)]);
        static IGNORE_LAST: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartB",false,true)]);
        match MODE {0=>&DUP,1=>&ID,2=>&EX,3=>&IGNORE,4=>&IGNORE_LAST,_=>&EXACT}
    }
}
impl<const MODE: u8> FromRowNamed for CompositeDeleteMetadata<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl<const MODE: u8> Validatable for CompositeDeleteMetadata<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { panic!("not used") }
}
impl<const MODE: u8> Persistable for CompositeDeleteMetadata<MODE> {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> { panic!("invalid metadata") }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_delete_entity_composite_rejects_ambiguous_or_ineligible_metadata() -> anyhow::Result<()> {
    let db = composite_delete_db().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeDeleteRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($mode:literal) => {{
            let error = GenericRepository::<CompositeDeleteMetadata<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).delete_by_entity_async(&CompositeDeleteMetadata::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::ExplicitKeyRequired)));
            assert_eq!(error.to_string(),"SQLite DELETE requires exactly one explicit non-identity key");
            assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")]);
        }}
    }
    reject!(0);reject!(1);reject!(2);reject!(3);reject!(4);reject!(5);
    Ok(())
}

#[derive(Debug)]
struct TripleDelete { mode: u8, last: SqlParam }
impl Entity for TripleDelete {
    fn table() -> &'static rquery_orm::TableMeta {
        static META: rquery_orm::TableMeta = rquery_orm::TableMeta {
            name:"Triple Deletes",schema:None,columns:&[],relations:&[],
            keys:&[
                rquery_orm::KeyMeta {column:"Part A",is_identity:false,ignore_in_update:false,ignore_in_insert:false},
                rquery_orm::KeyMeta {column:"Part B",is_identity:false,ignore_in_update:false,ignore_in_insert:false},
                rquery_orm::KeyMeta {column:"Part \"C\"",is_identity:false,ignore_in_update:false,ignore_in_insert:false},
            ],
        };
        &META
    }
}
impl FromRowNamed for TripleDelete {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for TripleDelete {
    fn validate(&self) -> Result<(), Vec<String>> { panic!("not used") }
}
impl Persistable for TripleDelete {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("Part B",SqlParam::Uuid(uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678").unwrap())),("Part A",SqlParam::I32(7))];
        if self.mode != 1 { values.insert(0,("Part \"C\"",self.last.clone())); }
        if self.mode == 2 { values.push(("PART \"C\"",SqlParam::I64(9000000002))); }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_delete_entity_three_parts_preserve_physical_siblings() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Triple Deletes" ("Part A" INTEGER NOT NULL,"Part B" TEXT NOT NULL,"Part ""C""" INTEGER NOT NULL,Label TEXT NOT NULL,PRIMARY KEY("Part A","Part B","Part ""C""")) WITHOUT ROWID;
        INSERT INTO "Triple Deletes" VALUES (7,'12345678-1234-5678-9abc-def012345678',9000000001,'Target'),(17,'12345678-1234-5678-9abc-def012345678',9000000001,'A sibling'),(7,'00000000-0000-0000-0000-000000000002',9000000001,'B sibling'),(7,'12345678-1234-5678-9abc-def012345678',9000000002,'C sibling');
        CREATE TEMP TABLE Verified(N INTEGER CHECK(N=1));"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<TripleDelete>::new(db);
    let siblings = r#"INSERT INTO Verified SELECT COUNT(*) FROM "Triple Deletes" WHERE "Part A"=17 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part ""C"""=9000000001 AND Label='A sibling';
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Deletes" WHERE "Part A"=7 AND "Part B"='00000000-0000-0000-0000-000000000002' AND "Part ""C"""=9000000001 AND Label='B sibling';
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Deletes" WHERE "Part A"=7 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part ""C"""=9000000002 AND Label='C sibling';"#;
    let before = r#"INSERT INTO Verified SELECT COUNT(*) FROM "Triple Deletes" WHERE "Part A"=7 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part ""C"""=9000000001 AND Label='Target' AND typeof("Part A")='integer' AND typeof("Part B")='text' AND typeof("Part ""C""")='integer';
        INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM "Triple Deletes" HAVING N=4);"#;
    for input in [TripleDelete{mode:1,last:SqlParam::I64(9000000001)},TripleDelete{mode:0,last:SqlParam::Null},TripleDelete{mode:2,last:SqlParam::I64(9000000001)}] {
        let error = repo.delete_by_entity_async(&input).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::MissingKeyValue)));
        assert_eq!(error.to_string(),"SQLite DELETE requires a non-NULL bound key");
        conn.execute_batch(siblings).await?;
        conn.execute_batch(before).await?;
    }
    repo.delete_by_entity_async(&TripleDelete{mode:0,last:SqlParam::I64(9000000099)}).await?;
    conn.execute_batch(siblings).await?;
    conn.execute_batch(before).await?;
    for _ in 0..2 {
        repo.delete_by_entity_async(&TripleDelete{mode:0,last:SqlParam::I64(9000000001)}).await?;
        conn.execute_batch(siblings).await?;
        conn.execute_batch(r#"INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM "Triple Deletes" HAVING N=3);"#).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_composite_nonunique_count_after_delete() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeEntityDeleteRecords(PartA INTEGER,PartB TEXT,Label TEXT); INSERT INTO CompositeEntityDeleteRecords VALUES (7,'A','North'),(7,'B','South'),(7,'B','Duplicate'),(17,'B','East');").await?;
    let repo = GenericRepository::<CompositeDeleteRecord>::new(db);
    let error = repo.delete_by_entity_async(&composite_row(7,"B","stale")).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::AffectedRows)));
    assert_eq!(error.to_string(),"SQLite DELETE affected more than one row");
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(17,"B","East")]);
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_composite_fk_trigger_prepare_and_closed() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let repo = GenericRepository::<CompositeDeleteRecord>::new(db);
    let target = composite_row(7,"B","stale");
    let error = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::Prepare)));
    assert_eq!(error.to_string(),"SQLite DELETE preparation failed");
    conn.execute_batch("CREATE TABLE CompositeEntityDeleteRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL,PRIMARY KEY(PartA,PartB));
        INSERT INTO CompositeEntityDeleteRecords VALUES (7,'A','North'),(7,'B','South'),(17,'B','East');
        CREATE TABLE Children(Id INTEGER PRIMARY KEY,A INTEGER NOT NULL,B TEXT NOT NULL,FOREIGN KEY(A,B) REFERENCES CompositeEntityDeleteRecords(PartA,PartB));
        INSERT INTO Children VALUES (1,7,'B'),(2,17,'B');
        CREATE TRIGGER skip_delete BEFORE DELETE ON CompositeEntityDeleteRecords WHEN OLD.PartA=7 AND OLD.PartB='A' BEGIN SELECT RAISE(IGNORE); END;
        CREATE TEMP TABLE Verified(N INTEGER CHECK(N=1));").await?;
    let all = || vec![composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")];
    let constraint = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,all());
    conn.execute_batch("INSERT INTO Verified SELECT COUNT(*) FROM Children WHERE Id=1 AND A=7 AND B='B'; INSERT INTO Verified SELECT COUNT(*) FROM Children WHERE Id=2 AND A=17 AND B='B'; INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM Children HAVING N=2);").await?;
    for _ in 0..2 {
        repo.delete_by_entity_async(&composite_row(7,"A","stale")).await?;
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,all());
    }
    conn.execute_batch("DELETE FROM Children WHERE Id=1;").await?;
    repo.delete_by_entity_async(&target).await?;
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(17,"B","East")]);
    conn.execute_batch("INSERT INTO Verified SELECT COUNT(*) FROM Children WHERE Id=2 AND A=17 AND B='B'; INSERT INTO Verified SELECT COUNT(*) FROM Children;").await?;
    conn.close().await?;
    let error = repo.delete_by_entity_async(&target).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(),Some(SqliteBatchError::Unusable)));
    err_01a::assert_classified::<SqliteDeleteError>(&constraint, "SQLite DELETE constraint violation", &["CompositeEntityDeleteRecords", "DELETE FROM", "FOREIGN KEY constraint failed"]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name="CompositeEntityDeleteRecords",sqlite)]
struct CompositeDeleteInsertExcluded {
    #[key(name="PartA",ignore_in_insert)]
    a:i32,
    #[key(name="PartB")]
    b:String,
    #[column(name="Label",ignore_in_update,ignore_in_delete)]
    label:String,
}
#[derive(Entity, Debug)]
#[table(name="CompositeEntityDeleteRecords",sqlite)]
struct CompositeDeleteIgnored {
    #[key(name="PartA")]
    #[column(ignore)]
    a:i32,
    #[key(name="PartB")]
    b:String,
}
#[derive(Entity, Debug)]
#[table(name="CompositeEntityDeleteRecords",sqlite)]
struct CompositeDeleteUpdateExcluded {
    #[key(name="PartA")]
    a:i32,
    #[key(name="PartB",ignore_in_update)]
    b:String,
}
#[tokio::test]
async fn sqlite_delete_entity_composite_hook_only_keys_and_exclusions() -> anyhow::Result<()> {
    for mode in [8,9] {
        let db = composite_delete_db().await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        let reader = GenericRepository::<CompositeDeleteRecord>::new(DatabaseRef::Sqlite(conn.clone()));
        if mode == 8 { GenericRepository::<CompositeDeleteManual<8>>::new(db).delete_by_entity_async(&CompositeDeleteManual::<8>).await?; }
        else { GenericRepository::<CompositeDeleteManual<9>>::new(db).delete_by_entity_async(&CompositeDeleteManual::<9>).await?; }
        assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(17,"B","East")]);
    }
    let db = composite_delete_db().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeDeleteRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = GenericRepository::<CompositeDeleteIgnored>::new(DatabaseRef::Sqlite(conn.clone())).delete_by_entity_async(&CompositeDeleteIgnored{a:7,b:"B".into()}).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::MissingKeyValue)));
    assert_eq!(error.to_string(),"SQLite DELETE requires a non-NULL bound key");
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")]);
    let error = GenericRepository::<CompositeDeleteUpdateExcluded>::new(DatabaseRef::Sqlite(conn.clone())).delete_by_entity_async(&CompositeDeleteUpdateExcluded{a:7,b:"B".into()}).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::ExplicitKeyRequired)));
    assert_eq!(error.to_string(),"SQLite DELETE requires exactly one explicit non-identity key");
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")]);
    GenericRepository::<CompositeDeleteInsertExcluded>::new(db).delete_by_entity_async(&CompositeDeleteInsertExcluded{a:7,b:"B".into(),label:"stale".into()}).await?;
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite_row(7,"A","North"),composite_row(17,"B","East")]);
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_composite_crud_and_scalar_boundaries() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeEntityDeleteRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL,PRIMARY KEY(PartA,PartB));").await?;
    let repo = GenericRepository::<CompositeDeleteRecord>::new(db);
    for row in [composite_row(7,"A","North"),composite_row(7,"B","South"),composite_row(17,"B","East")] { repo.insert_async(&row).await?; }
    let changed = composite_row(7,"B","Updated");
    repo.update_async(&changed).await?;
    for deleted in [false,true] {
        if deleted { repo.delete_by_entity_async(&changed).await?; }
        let expected = || {
            let mut rows = vec![composite_row(7,"A","North")];
            if !deleted { rows.push(composite_row(7,"B","Updated")); }
            rows.push(composite_row(17,"B","East")); rows
        };
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
        assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err().to_string(),"SQLite key lookup requires exactly one primary key");
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
        let error = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteDeleteError>(),Some(SqliteDeleteError::ExplicitKeyRequired)));
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
        let error = repo.insert_returning_id_async(&changed).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(),Some(rquery_orm::SqliteInsertError::GeneratedKeyRequired)));
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    }
    Ok(())
}
