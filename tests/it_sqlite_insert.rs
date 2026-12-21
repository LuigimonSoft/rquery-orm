#[path = "support/inc_val_01.rs"]
mod inc_val_01;

#[tokio::test]
async fn sqlite_validation_complement_red() -> anyhow::Result<()> {
    inc_val_01::sqlite_validation_complement_red().await
}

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
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::ConstraintViolation)));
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
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::ConstraintViolation)));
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

use rquery_orm::{FromRowNamed, Persistable, PlaceholderStyle, SqlParam, SqliteInsertError, Validatable};

#[derive(Debug)]
struct ManualInsert<const MODE: u8>;
impl<const MODE: u8> Entity for ManualInsert<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl<const MODE: u8> FromRowNamed for ManualInsert<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn supports_sqlite() -> bool { true }
}
impl<const MODE: u8> Validatable for ManualInsert<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> {
        if MODE == 4 { Err(vec!["invalid fixture".into()]) } else { Ok(()) }
    }
}
impl<const MODE: u8> Persistable for ManualInsert<MODE> {
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) {
        record(8, "Manual", 3, true, None).build_insert(style)
    }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        record(8, "Manual", 3, true, None).build_update(style)
    }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        record(8, "Manual", 3, true, None).build_delete(style)
    }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        Record::build_delete_by_key(key, style)
    }
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = record(8, "Manual", 3, true, None).sqlite_insert_values()?;
        match MODE {
            1 => values.push(("id", SqlParam::I32(9))),
            2 => values.retain(|(name, _)| *name != "Id"),
            3 => values[0].1 = SqlParam::Null,
            5 => values.push(("NAME", SqlParam::Text("Other".into()))),
            6 => values.iter_mut().find(|(name, _)| *name == "Name").unwrap().1 = SqlParam::Null,
            7 => values.push(("Id", SqlParam::I32(10))),
            _ => {}
        }
        Some(values)
    }
}

#[tokio::test]
async fn sqlite_insert_manual_hook_rejects_repeated_columns() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<ManualInsert<1>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::DuplicateColumn)));
    assert_eq!(error.to_string(), "SQLite INSERT contains a duplicate column");
    let repo = GenericRepository::<ManualInsert<5>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::DuplicateColumn)));
    assert_eq!(error.to_string(), "SQLite INSERT contains a duplicate column");
    let repo = GenericRepository::<ManualInsert<7>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::DuplicateColumn)));
    assert!(GenericRepository::<Record>::new(db).Select().to_list_async().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_manual_hook_validates_key_and_entity() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<ManualInsert<2>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::MissingKeyValue)));
    let repo = GenericRepository::<ManualInsert<3>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::MissingKeyValue)));
    let repo = GenericRepository::<ManualInsert<4>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&ManualInsert).await.unwrap_err();
    assert_eq!(error.to_string(), "Entity validation failed");
    assert_eq!(error.downcast_ref::<rquery_orm::EntityValidationError>(), Some(&rquery_orm::EntityValidationError::Rejected));
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    assert!(reader.Select().to_list_async().await?.is_empty());
    let repo = GenericRepository::<ManualInsert<0>>::new(db);
    repo.insert_async(&ManualInsert).await?;
    assert_eq!(reader.Select().to_list_async().await?, vec![record(8, "Manual", 3, true, None)]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_schema_without_unique_allows_repeated_metadata_key() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE InsertRecords (Id INTEGER NOT NULL, Name TEXT, Quantity INTEGER, Active INTEGER, Stamp TEXT, Note TEXT);").await?;
    let repo = GenericRepository::<Record>::new(db);
    repo.insert_async(&record(1, "First", 1, true, None)).await?;
    repo.insert_async(&record(1, "Second", 2, false, None)).await?;
    let rows = repo.Select().OrderBy("Quantity").to_list_async().await?;
    assert_eq!(rows, vec![record(1, "First", 1, true, None), record(1, "Second", 2, false, None)]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_overrides_schema_ignore_policy() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE InsertRecords (Id INTEGER PRIMARY KEY ON CONFLICT IGNORE, Name TEXT, Quantity INTEGER, Active INTEGER, Stamp TEXT, Note TEXT);").await?;
    let repo = GenericRepository::<Record>::new(db);
    let original = record(1, "First", 1, true, None);
    repo.insert_async(&original).await?;
    let error = repo.insert_async(&record(1, "Second", 2, false, None)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ConstraintViolation)));
    assert_eq!(repo.Select().to_list_async().await?, vec![original]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_constraint_and_zero_count_errors_leave_connection_usable() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE Allowed (Id INTEGER PRIMARY KEY); INSERT INTO Allowed VALUES (1), (2), (3), (4);
        CREATE TABLE InsertRecords (Id INTEGER PRIMARY KEY REFERENCES Allowed(Id), Name TEXT NOT NULL, Quantity INTEGER CHECK (Quantity > 0), Active INTEGER, Stamp TEXT, Note TEXT);
        CREATE TRIGGER skip_record BEFORE INSERT ON InsertRecords WHEN NEW.Id = 3 BEGIN SELECT RAISE(IGNORE); END;").await?;
    let manual = GenericRepository::<ManualInsert<6>>::new(DatabaseRef::Sqlite(conn.clone()));
    // Id 8 is allowed so this fixture specifically fails NOT NULL on Name.
    conn.execute_batch("INSERT INTO Allowed VALUES (8);").await?;
    let error = manual.insert_async(&ManualInsert).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ConstraintViolation)));
    assert_eq!(error.to_string(), "SQLite INSERT constraint violation");
    let repo = GenericRepository::<Record>::new(db);
    for value in [record(1, "Check fixture", -1, true, None), record(99, "Foreign fixture", 1, true, None)] {
        let error = repo.insert_async(&value).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ConstraintViolation)));
        assert!(!format!("{error:?}").contains(&value.name));
    }
    let error = repo.insert_async(&record(3, "Skipped", 1, true, None)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::AffectedRows)));
    assert!(repo.Select().to_list_async().await?.is_empty());
    let valid = record(4, "Valid", 1, true, None);
    repo.insert_async(&valid).await?;
    assert_eq!(repo.Select().to_list_async().await?, vec![valid]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "InsertRecords", sqlite)]
struct IgnoredInsertKey {
    #[key(name = "Id")]
    #[column(ignore)]
    id: i32,
}

#[tokio::test]
async fn sqlite_insert_rejects_ignored_key() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<IgnoredInsertKey>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&IgnoredInsertKey { id: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::MissingKeyValue)));
    assert!(GenericRepository::<Record>::new(db).Select().to_list_async().await?.is_empty());
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "Typed Inserts", sqlite)]
struct TypedInsert {
    #[key(name = "Record Id")]
    id: uuid::Uuid,
    #[column(name = "Amount Text")]
    amount: String,
    #[column(name = "Ignored Value", ignore)]
    ignored: String,
    #[column(name = "Server Default", ignore_in_insert)]
    defaulted: String,
}

// This manual adapter supplies Decimal and BLOB values without depending
// on the server derive decoders for those types.
#[derive(Debug)]
struct TypedManual {
    base: TypedInsert,
    amount: rust_decimal::Decimal,
    bytes: Vec<u8>,
}
impl Entity for TypedManual {
    fn table() -> &'static rquery_orm::TableMeta { TypedInsert::table() }
}
impl FromRowNamed for TypedManual {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for TypedManual {
    fn validate(&self) -> Result<(), Vec<String>> { self.base.validate() }
}
impl Persistable for TypedManual {
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) {
        self.base.build_insert(style)
    }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        self.base.build_update(style)
    }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        self.base.build_delete(style)
    }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        TypedInsert::build_delete_by_key(key, style)
    }
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = self.base.sqlite_insert_values()?;
        values.iter_mut().find(|(name, _)| *name == "Amount Text")?.1 = SqlParam::Decimal(self.amount);
        values.push(("Binary\"Data", SqlParam::Bytes(self.bytes.clone())));
        Some(values)
    }
}

#[tokio::test]
async fn sqlite_insert_uuid_decimal_blob_exclusions_and_quoted_identifiers() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Typed Inserts" (
        "Record Id" TEXT PRIMARY KEY NOT NULL,
        "Amount Text" TEXT NOT NULL,
        "Ignored Value" TEXT NOT NULL DEFAULT 'ignored default',
        "Server Default" TEXT NOT NULL DEFAULT 'insert default',
        "Binary""Data" BLOB NOT NULL
    ) WITHOUT ROWID;"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<TypedManual>::new(db);
    let id = uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    let amount = rust_decimal::Decimal::from_str_exact("12345678901234567890.123400")?;
    let value = TypedManual {
        base: TypedInsert { id, amount: "not used".into(), ignored: "local ignored".into(), defaulted: "local default".into() },
        amount, bytes: vec![0, 255, 42],
    };
    repo.insert_async(&value).await?;
    // Constant read-back assertion via trusted fixture SQL: the public
    // SELECT builder does not yet quote arbitrary table/column names.
    conn.execute_batch(r#"CREATE TEMP TABLE Verified (N INTEGER CHECK (N = 1));
        INSERT INTO Verified SELECT COUNT(*) FROM "Typed Inserts"
        WHERE "Record Id" = '12345678-1234-5678-9abc-def012345678'
          AND typeof("Record Id") = 'text'
          AND "Amount Text" = '12345678901234567890.123400'
          AND typeof("Amount Text") = 'text'
          AND "Binary""Data" = X'00FF2A'
          AND typeof("Binary""Data") = 'blob'
          AND "Ignored Value" = 'ignored default'
          AND "Server Default" = 'insert default';
        INSERT INTO Verified SELECT COUNT(*) FROM "Typed Inserts";"#).await?;
    Ok(())
}

#[derive(Debug)]
struct LegacyPersistable;
impl Entity for LegacyPersistable {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl FromRowNamed for LegacyPersistable {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for LegacyPersistable {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
// Deliberately implements only the four pre-existing methods.
impl Persistable for LegacyPersistable {
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) {
        record(8, "Manual", 3, true, None).build_insert(style)
    }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        record(8, "Manual", 3, true, None).build_update(style)
    }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        record(8, "Manual", 3, true, None).build_delete(style)
    }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) {
        Record::build_delete_by_key(key, style)
    }
}

#[tokio::test]
async fn sqlite_insert_default_hook_and_legacy_sql_remain_compatible() -> anyhow::Result<()> {
    let expected = record(8, "Manual", 3, true, None);
    for (style, placeholders) in [(PlaceholderStyle::AtP, "@P1, @P2, @P3, @P4, @P5, @P6"),
                                  (PlaceholderStyle::Dollar, "$1, $2, $3, $4, $5, $6")] {
        let (sql, params, identity) = LegacyPersistable.build_insert(style);
        assert_eq!(sql, format!("INSERT INTO InsertRecords (Id, Name, Quantity, Active, Stamp, Note) VALUES ({placeholders})"));
        assert_eq!(params, vec![SqlParam::I32(8), SqlParam::Text("Manual".into()), SqlParam::I64(3),
            SqlParam::Bool(true), SqlParam::DateTime(expected.stamp), SqlParam::Null]);
        assert!(!identity);
    }
    assert!(LegacyPersistable.sqlite_insert_values().is_none());
    let db = connect_sqlite(":memory:").await?;
    setup(&db).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let repo = GenericRepository::<LegacyPersistable>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.insert_async(&LegacyPersistable).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::MappingNotEnabled)));
    assert!(GenericRepository::<Record>::new(db).Select().to_list_async().await?.is_empty());
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "CompositeInsertRecords", sqlite)]
struct CompositeRecord {
    #[key(name = "PartA")]
    part_a: i32,
    #[key(name = "PartB")]
    part_b: String,
    #[column(name = "Label")]
    label: String,
}

fn composite(a: i32, b: &str, label: &str) -> CompositeRecord {
    CompositeRecord { part_a: a, part_b: b.into(), label: label.into() }
}

async fn composite_fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeInsertRecords (
        PartA INTEGER NOT NULL,
        PartB TEXT COLLATE BINARY NOT NULL,
        Label TEXT NOT NULL,
        PRIMARY KEY (PartA, PartB)
    ) WITHOUT ROWID;").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_insert_composite_explicit_preserves_both_key_parts() -> anyhow::Result<()> {
    let repo = GenericRepository::<CompositeRecord>::new(composite_fixture().await?);
    let first = composite(7, "A", "North");
    let second = composite(7, "O'Connor", "South");
    let sibling = composite(17, "A", "East");
    let _: () = repo.insert_async(&first).await?;
    let _: () = repo.insert_async(&second).await?;
    let _: () = repo.insert_async(&sibling).await?;
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?, vec![first, second, sibling]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_composite_explicit_rejects_full_duplicate_without_overwrite() -> anyhow::Result<()> {
    let db = composite_fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Seed only this constraint fixture so RED reaches the duplicate operation.
    conn.execute_batch("INSERT INTO CompositeInsertRecords VALUES (7,'A','North'),(7,'B','South'),(17,'A','East');").await?;
    let repo = GenericRepository::<CompositeRecord>::new(db);
    let error = repo.insert_async(&composite(7, "A", "Replacement")).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(), Some(rquery_orm::SqliteInsertError::ConstraintViolation)), "{error}");
    assert_eq!(error.to_string(), "SQLite INSERT constraint violation");
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?, vec![composite(7,"A","North"),composite(7,"B","South"),composite(17,"A","East")]);
    let next = composite(7, "C", "West");
    repo.insert_async(&next).await?;
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?, vec![composite(7,"A","North"),composite(7,"B","South"),next,composite(17,"A","East")]);
    Ok(())
}

#[derive(Debug)]
struct CompositeManual<const MODE: u8>;
impl<const MODE: u8> Entity for CompositeManual<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { CompositeRecord::table() }
}
impl<const MODE: u8> FromRowNamed for CompositeManual<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl<const MODE: u8> Validatable for CompositeManual<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl<const MODE: u8> Persistable for CompositeManual<MODE> {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("parta", SqlParam::I32(7)), ("PARTB", SqlParam::Text("A".into())), ("Label", SqlParam::Text("North".into()))];
        match MODE {
            1 => { values.remove(0); }
            2 => { values.remove(1); }
            3 => values[0].1 = SqlParam::Null,
            4 => values[1].1 = SqlParam::Null,
            5 => values.push(("PartB", SqlParam::Text("B".into()))),
            _ => {}
        }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

#[tokio::test]
async fn sqlite_insert_composite_manual_requires_every_non_null_key_part() -> anyhow::Result<()> {
    let db = composite_fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($mode:literal, $variant:ident) => {{
            let error = GenericRepository::<CompositeManual<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).insert_async(&CompositeManual::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::$variant)));
            assert!(reader.Select().to_list_async().await?.is_empty());
        }}
    }
    reject!(1, MissingKeyValue);
    reject!(2, MissingKeyValue);
    reject!(3, MissingKeyValue);
    reject!(4, MissingKeyValue);
    reject!(5, DuplicateColumn);
    GenericRepository::<CompositeManual<0>>::new(db).insert_async(&CompositeManual::<0>).await?;
    assert_eq!(reader.Select().to_list_async().await?, vec![composite(7,"A","North")]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "CompositeInsertRecords", sqlite)]
struct CompositeIdentity {
    #[key(name = "PartA", is_identity = true)]
    part_a: i32,
    #[key(name = "PartB")]
    part_b: String,
}

#[derive(Entity, Debug)]
#[table(name = "CompositeInsertRecords", sqlite)]
struct CompositeExcluded {
    #[key(name = "PartA")]
    part_a: i32,
    #[key(name = "PartB", ignore_in_insert)]
    part_b: String,
}

#[tokio::test]
async fn sqlite_insert_composite_rejects_identity_and_excluded_key_parts() -> anyhow::Result<()> {
    let db = composite_fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = GenericRepository::<CompositeIdentity>::new(DatabaseRef::Sqlite(conn.clone())).insert_async(&CompositeIdentity { part_a: 7, part_b: "A".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    assert!(reader.Select().to_list_async().await?.is_empty());
    let error = GenericRepository::<CompositeExcluded>::new(db).insert_async(&CompositeExcluded { part_a: 7, part_b: "A".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ExplicitKeyRequired)));
    assert!(reader.Select().to_list_async().await?.is_empty());
    Ok(())
}

#[derive(Debug)]
struct AmbiguousComposite<const MODE: u8>;
impl<const MODE: u8> Entity for AmbiguousComposite<MODE> {
    fn table() -> &'static rquery_orm::TableMeta {
        const fn key(column: &'static str, identity: bool, excluded: bool) -> rquery_orm::KeyMeta {
            rquery_orm::KeyMeta { column, is_identity: identity, ignore_in_insert: excluded, ignore_in_update: false }
        }
        const fn table(keys: &'static [rquery_orm::KeyMeta]) -> rquery_orm::TableMeta {
            rquery_orm::TableMeta { name: "CompositeInsertRecords", schema: None, columns: &[], relations: &[], keys }
        }
        static CASE: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("parta",false,false)]);
        static EXACT: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartA",false,false)]);
        static IDENTITY_LAST: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartB",true,false)]);
        static EXCLUDED_FIRST: rquery_orm::TableMeta = table(&[key("PartA",false,true),key("PartB",false,false)]);
        match MODE { 0 => &CASE, 1 => &EXACT, 2 => &IDENTITY_LAST, 3 => &EXCLUDED_FIRST, _ => CompositeRecord::table() }
    }
}
impl<const MODE: u8> FromRowNamed for AmbiguousComposite<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { MODE != 5 }
}
impl<const MODE: u8> Validatable for AmbiguousComposite<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> {
        if MODE == 6 { Err(vec!["invalid fixture".into()]) } else { Ok(()) }
    }
}
impl<const MODE: u8> Persistable for AmbiguousComposite<MODE> {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        match MODE {
            0 | 1 => Some(vec![("PartA",SqlParam::I32(7)),("Label",SqlParam::Text("North".into()))]),
            4 => None,
            _ => panic!("metadata or validation must reject before hook"),
        }
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

#[tokio::test]
async fn sqlite_insert_composite_rejects_ambiguous_metadata_and_invalid_hooks() -> anyhow::Result<()> {
    let db = composite_fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<CompositeRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    reader.insert_async(&composite(17,"A","Seed")).await?;
    macro_rules! reject {
        ($mode:literal, $variant:ident, $message:literal) => {{
            let error = GenericRepository::<AmbiguousComposite<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).insert_async(&AmbiguousComposite::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::$variant)));
            assert_eq!(error.to_string(), $message);
            assert_eq!(reader.Select().to_list_async().await?,vec![composite(17,"A","Seed")]);
        }}
    }
    reject!(0, DuplicateColumn, "SQLite INSERT contains a duplicate column");
    reject!(1, DuplicateColumn, "SQLite INSERT contains a duplicate column");
    reject!(2, ExplicitKeyRequired, "SQLite INSERT requires explicit non-identity keys");
    reject!(3, ExplicitKeyRequired, "SQLite INSERT requires explicit non-identity keys");
    reject!(4, MappingNotEnabled, "SQLite entity INSERT mapping is not enabled");
    reject!(5, MappingNotEnabled, "SQLite entity INSERT mapping is not enabled");
    let error = GenericRepository::<AmbiguousComposite<6>>::new(db).insert_async(&AmbiguousComposite::<6>).await.unwrap_err();
    // Preserve existing explicit INSERT validation semantics (not the generated terminal).
    assert_eq!(error.to_string(), "Entity validation failed");
    assert_eq!(error.downcast_ref::<rquery_orm::EntityValidationError>(), Some(&rquery_orm::EntityValidationError::Rejected));
    assert_eq!(reader.Select().to_list_async().await?,vec![composite(17,"A","Seed")]);
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_composite_overrides_physical_conflict_policies() -> anyhow::Result<()> {
    for constraint in ["PRIMARY KEY (PartA,PartB) ON CONFLICT REPLACE", "PRIMARY KEY (PartA,PartB) ON CONFLICT IGNORE", "UNIQUE (PartA,PartB) ON CONFLICT REPLACE", "UNIQUE (PartA,PartB) ON CONFLICT IGNORE"] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(&format!("CREATE TABLE CompositeInsertRecords (PartA INTEGER NOT NULL, PartB TEXT NOT NULL, Label TEXT NOT NULL, {constraint});")).await?;
        let repo = GenericRepository::<CompositeRecord>::new(db);
        for row in [composite(7,"A","North"),composite(7,"B","South"),composite(17,"A","East")] {
            repo.insert_async(&row).await?;
        }
        let error = repo.insert_async(&composite(7,"A","Replacement")).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::ConstraintViolation)));
        assert_eq!(error.to_string(),"SQLite INSERT constraint violation");
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite(7,"A","North"),composite(7,"B","South"),composite(17,"A","East")]);
        repo.insert_async(&composite(7,"C","West")).await?;
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite(7,"A","North"),composite(7,"B","South"),composite(7,"C","West"),composite(17,"A","East")]);
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_composite_without_physical_uniqueness_permits_duplicates() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeInsertRecords (PartA INTEGER NOT NULL, PartB TEXT NOT NULL, Label TEXT NOT NULL);").await?;
    let repo = GenericRepository::<CompositeRecord>::new(db);
    for row in [composite(7,"A","First"),composite(7,"A","Second"),composite(7,"B","Sibling")] {
        repo.insert_async(&row).await?;
    }
    assert_eq!(repo.Select().OrderBy("PartA, PartB, Label").to_list_async().await?,vec![composite(7,"A","First"),composite(7,"A","Second"),composite(7,"B","Sibling")]);
    Ok(())
}

#[derive(Debug)]
struct TripleManual { last: Option<SqlParam>, label: &'static str }
impl Entity for TripleManual {
    fn table() -> &'static rquery_orm::TableMeta {
        static META: rquery_orm::TableMeta = rquery_orm::TableMeta {
            name: "Triple Records", schema: None, columns: &[], relations: &[],
            keys: &[
                rquery_orm::KeyMeta { column:"Part A",is_identity:false,ignore_in_insert:false,ignore_in_update:false },
                rquery_orm::KeyMeta { column:"Part B",is_identity:false,ignore_in_insert:false,ignore_in_update:false },
                rquery_orm::KeyMeta { column:"Part C",is_identity:false,ignore_in_insert:false,ignore_in_update:false },
            ],
        };
        &META
    }
}
impl FromRowNamed for TripleManual {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for TripleManual {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl Persistable for TripleManual {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("Part B",SqlParam::Uuid(uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678").unwrap())),("Label",SqlParam::Text(self.label.into())),("Part A",SqlParam::I32(7))];
        if let Some(last) = &self.last { values.insert(0,("Part C",last.clone())); }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_insert_three_parts_preserves_manual_hook_association() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Triple Records" ("Part A" INTEGER NOT NULL, "Part B" TEXT NOT NULL, "Part C" TEXT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY ("Part A","Part B","Part C")) WITHOUT ROWID; CREATE TEMP TABLE Verified (N INTEGER CHECK(N=1));"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<TripleManual>::new(db);
    for (last,label) in [("A","North"),("O'Connor","South")] {
        repo.insert_async(&TripleManual { last:Some(SqlParam::Text(last.into())),label }).await?;
    }
    for last in [None,Some(SqlParam::Null)] {
        let error = repo.insert_async(&TripleManual {last,label:"Invalid"}).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::MissingKeyValue)));
    }
    let error = repo.insert_async(&TripleManual {last:Some(SqlParam::Text("A".into())),label:"Replacement"}).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::ConstraintViolation)));
    assert_eq!(error.to_string(),"SQLite INSERT constraint violation");
    conn.execute_batch(r#"INSERT INTO Verified SELECT COUNT(*) FROM "Triple Records" WHERE "Part A"=7 AND typeof("Part A")='integer' AND "Part B"='12345678-1234-5678-9abc-def012345678' AND typeof("Part B")='text' AND "Part C"='A' AND Label='North';
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Records" WHERE "Part A"=7 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part C"='O''Connor' AND Label='South';
        INSERT INTO Verified SELECT COUNT(*)-1 FROM "Triple Records";"#).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_insert_composite_does_not_enable_scalar_lookup_delete_or_generated_key() -> anyhow::Result<()> {
    let repo = GenericRepository::<CompositeRecord>::new(composite_fixture().await?);
    repo.insert_async(&composite(7,"A","North")).await?;
    repo.insert_async(&composite(7,"B","South")).await?;
    let changed = composite(7,"A","Changed");
    let error = repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert_eq!(error.to_string(),"SQLite key lookup requires exactly one primary key");
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite(7,"A","North"),composite(7,"B","South")]);
    let error = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteDeleteError>(),Some(rquery_orm::SqliteDeleteError::ExplicitKeyRequired)));
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite(7,"A","North"),composite(7,"B","South")]);
    let error = repo.insert_returning_id_async(&changed).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::GeneratedKeyRequired)));
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![composite(7,"A","North"),composite(7,"B","South")]);
    Ok(())
}

#[path = "sqlite_contract/transaction_cases.rs"]
mod transaction_cases;

// Use the paired local RED/GREEN fixture with a typed production regression oracle.
#[tokio::test]
async fn sqlite_insert_explicit_key_distinguishes_busy_and_constraint() -> anyhow::Result<()> {
    use std::time::Duration;
    use tokio::time::timeout;
    let limit = Duration::from_secs(15);
    let dir = TempDirectory::new()?;
    let path = dir.0.join("typed-insert.sqlite");
    let db = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => { std::mem::forget(dir); return Err(error.into()); }
    };
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let original = || record(1, "Seed", 7, true, None);
    let fresh = record(2, "private-busy-value", 8, false, None);
    let duplicate = record(1, "private-constraint-value", 99, false, None);
    let controls: anyhow::Result<_> = async {
        timeout(limit, setup(&db)).await??;
        timeout(limit, conn.execute_batch("PRAGMA busy_timeout=0;
            CREATE TEMP TABLE TimeoutCheck (N INTEGER NOT NULL CHECK(N=0));
            INSERT INTO TimeoutCheck SELECT timeout FROM pragma_busy_timeout;
            CREATE TEMP TABLE TimeoutCount (N INTEGER NOT NULL CHECK(N=1));
            INSERT INTO TimeoutCount SELECT count(*) FROM TimeoutCheck;")).await??;
        eprintln!("CONTROL: busy_timeout readback = 0, exactly one row");
        let repo = GenericRepository::<Record>::new(db);
        timeout(limit, repo.insert_async(&original())).await??;
        assert_eq!(timeout(limit, repo.Select().OrderBy("InsertRecords.Id").to_list_async()).await??, vec![original()]);
        let mut locker = rusqlite::Connection::open(&path)?;
        locker.busy_timeout(Duration::ZERO)?;
        let source: String = locker.query_row("SELECT sqlite_source_id()", [], |r| r.get(0))?;
        eprintln!("SQLite {} source {source}", rusqlite::version());
        let lock = locker.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let observed = timeout(limit, repo.insert_async(&fresh)).await;
        lock.rollback()?;
        drop(locker);
        let busy = observed?.expect_err("contended INSERT must be rejected");
        assert_eq!(timeout(limit, repo.Select().OrderBy("InsertRecords.Id").to_list_async()).await??, vec![original()]);
        let constraint = timeout(limit, repo.insert_async(&duplicate)).await?
            .expect_err("duplicate INSERT must be rejected");
        assert_eq!(timeout(limit, repo.Select().OrderBy("InsertRecords.Id").to_list_async()).await??, vec![original()]);
        timeout(limit, repo.insert_async(&fresh)).await??;
        Ok((busy, constraint))
    }.await;
    if let Err(error) = timeout(limit, conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        std::mem::forget(dir);
        return Err(error);
    }
    let (busy, constraint) = controls?;
    let reopened = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => { std::mem::forget(dir); return Err(error.into()); }
    };
    let DatabaseRef::Sqlite(reopened_conn) = &reopened else { anyhow::bail!("expected SQLite"); };
    let reopened_conn = reopened_conn.clone();
    let reader = GenericRepository::<Record>::new(reopened);
    let persisted = timeout(limit, reader.Select().OrderBy("InsertRecords.Id").to_list_async()).await;
    drop(reader);
    if let Err(error) = timeout(limit, reopened_conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        std::mem::forget(dir);
        return Err(error);
    }
    assert_eq!(persisted??, vec![original(), fresh]);
    std::fs::remove_dir_all(&dir.0)?;
    assert!(!dir.0.exists());
    eprintln!("CONTROL: rejection, explicit recovery, reopen and cleanup passed");

    assert!(matches!(busy.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::Busy)));
    assert!(matches!(constraint.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::ConstraintViolation)));
    for (error, message, secret) in [
        (&busy, "SQLite INSERT database is busy", "private-busy-value"),
        (&constraint, "SQLite INSERT constraint violation", "private-constraint-value"),
    ] {
        assert_eq!(error.to_string(), message);
        assert_eq!(error.chain().count(), 1);
        for rendered in [format!("{error}"), format!("{error:?}"), format!("{error:#}"), format!("{error:#?}")] {
            for forbidden in [secret, "InsertRecords", "typed-insert.sqlite", "INSERT OR ABORT", "UNIQUE constraint failed", "database is locked"] {
                assert!(!rendered.contains(forbidden), "public diagnostic was not redacted");
            }
        }
    }
    eprintln!("CONTROL: public error surface checks passed");
    Ok(())
}
