#[path = "support/err_01a.rs"]
mod err_01a;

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
    let constraint = repo.update_async(&value).await.unwrap_err();
    assert!(!format!("{constraint:?}").contains("Fixture note"));
    assert_eq!(repo.Select().to_list_async().await?, vec![first()]);
    repo.update_async(&first()).await?;
    conn.close().await?;
    let error = repo.update_async(&first()).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    err_01a::assert_classified::<SqliteUpdateError>(&constraint, "SQLite UPDATE constraint violation", &["Fixture note", "UpdateRecords", "UPDATE OR ABORT", "CHECK constraint failed"]);
    Ok(())
}

use rquery_orm::{FromRowNamed, Persistable, PlaceholderStyle, SqliteUpdateError, Validatable};

#[tokio::test]
async fn sqlite_update_nonunique_key_reports_error_after_both_matching_rows_change() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER, Name TEXT, Quantity INTEGER, Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (7, 'Other', 4, 0, NULL), (17, 'Second', 9, 0, NULL);").await?;
    let repo = GenericRepository::<Record>::new(db);
    let changed = Record { name: "Changed".into(), quantity: 12, ..first() };
    let error = repo.update_async(&changed).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::AffectedRows)));
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], changed);
    assert_eq!(rows[1], changed);
    assert_eq!(rows[2], second());
    Ok(())
}

#[tokio::test]
async fn sqlite_update_trigger_ignore_is_successful_zero_direct_changes() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT, Quantity INTEGER, Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);
        CREATE TRIGGER skip_update BEFORE UPDATE ON UpdateRecords WHEN OLD.Id = 7 BEGIN SELECT RAISE(IGNORE); END;").await?;
    let repo = GenericRepository::<Record>::new(db);
    repo.update_async(&Record { name: "Skipped".into(), ..first() }).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    Ok(())
}

#[derive(Debug)]
struct Manual<const MODE: u8>;
impl<const MODE: u8> Entity for Manual<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl<const MODE: u8> FromRowNamed for Manual<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn supports_sqlite() -> bool { true }
}
impl<const MODE: u8> Validatable for Manual<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> {
        if MODE == 5 { Err(vec!["invalid fixture".into()]) } else { Ok(()) }
    }
}
impl<const MODE: u8> Persistable for Manual<MODE> {
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { first().build_insert(style) }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { first().build_update(style) }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { first().build_delete(style) }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { Record::build_delete_by_key(key, style) }
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("Name", SqlParam::Text("Manual".into())), ("iD", SqlParam::I32(7)),
            ("Quantity", SqlParam::I64(23)), ("Note", SqlParam::Text("restored".into()))];
        match MODE {
            1 => values.push(("Id", SqlParam::I32(17))),
            2 => values.push(("NAME", SqlParam::Text("Other".into()))),
            3 => { values.remove(1); },
            4 => values[1].1 = SqlParam::Null,
            6 => values.push(("Active", SqlParam::Null)),
            7 => values.push(("Active", SqlParam::I32(99))),
            _ => {}
        }
        Some(values)
    }
}

#[derive(Debug)]
struct DefaultHook;
impl Entity for DefaultHook {
    fn table() -> &'static rquery_orm::TableMeta { Record::table() }
}
impl FromRowNamed for DefaultHook {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { Ok(Self) }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for DefaultHook {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl Persistable for DefaultHook {
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { first().build_insert(style) }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { first().build_update(style) }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { first().build_delete(style) }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { Record::build_delete_by_key(key, style) }
}

#[tokio::test]
async fn sqlite_update_manual_hooks_and_metadata_are_validated_before_writing() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT, Quantity INTEGER, Active INTEGER, Note TEXT);
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);
        CREATE TRIGGER preserve_key BEFORE UPDATE OF Id ON UpdateRecords BEGIN SELECT RAISE(ABORT, 'key must not be assigned'); END;").await?;
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($ty:ty, $value:expr, $variant:ident) => {{
            let repo = GenericRepository::<$ty>::new(DatabaseRef::Sqlite(conn.clone()));
            let error = repo.update_async(&$value).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteUpdateError>(), Some(SqliteUpdateError::$variant)));
            assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
            error
        }};
    }
    for error in [reject!(Manual<1>, Manual, DuplicateColumn), reject!(Manual<2>, Manual, DuplicateColumn)] {
        assert_eq!(error.to_string(), "SQLite UPDATE contains a duplicate column");
    }
    reject!(Manual<3>, Manual, MissingKeyValue);
    reject!(Manual<4>, Manual, MissingKeyValue);
    reject!(DefaultHook, DefaultHook, MappingNotEnabled);
    let repo = GenericRepository::<Manual<5>>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = repo.update_async(&Manual).await.unwrap_err();
    assert_eq!(error.to_string(), "Entity validation failed");
    assert_eq!(error.downcast_ref::<rquery_orm::EntityValidationError>(), Some(&rquery_orm::EntityValidationError::Rejected));
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    let repo = GenericRepository::<Manual<0>>::new(db);
    repo.update_async(&Manual).await?;
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?,
        vec![Record { name: "Manual".into(), quantity: 23, note: Some("restored".into()), ..first() }, second()]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "Typed Updates", sqlite)]
struct TypedBase {
    #[column(name = "Amount Text")]
    amount: String,
    #[key(name = "Record Id")]
    id: uuid::Uuid,
    #[column(name = "Stamp")]
    stamp: chrono::NaiveDateTime,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}
#[derive(Debug)]
struct TypedManual {
    base: TypedBase,
    amount: rust_decimal::Decimal,
    bytes: Vec<u8>,
}
impl Entity for TypedManual {
    fn table() -> &'static rquery_orm::TableMeta { TypedBase::table() }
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
    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { self.base.build_insert(style) }
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { self.base.build_update(style) }
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { self.base.build_delete(style) }
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { TypedBase::build_delete_by_key(key, style) }
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = self.base.sqlite_update_values()?;
        values.iter_mut().find(|(name, _)| *name == "Amount Text")?.1 = SqlParam::Decimal(self.amount);
        values.push(("Binary\"Data", SqlParam::Bytes(self.bytes.clone())));
        Some(values)
    }
}

#[tokio::test]
async fn sqlite_update_typed_values_and_quoted_identifiers_preserve_sibling() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Typed Updates" ("Record Id" TEXT PRIMARY KEY, "Amount Text" TEXT, "Stamp" TEXT, "Note" TEXT, "Binary""Data" BLOB) WITHOUT ROWID;
        INSERT INTO "Typed Updates" VALUES ('12345678-1234-5678-9abc-def012345678', '1.00', '2025-01-01 00:00:00', NULL, X'01'),
            ('00000000-0000-0000-0000-000000000002', '2.00', '2025-01-01 00:00:00', 'sibling', X'02');
        CREATE TRIGGER preserve_key BEFORE UPDATE OF "Record Id" ON "Typed Updates" BEGIN SELECT RAISE(ABORT, 'key must not be assigned'); END;"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<TypedManual>::new(db);
    let value = TypedManual {
        base: TypedBase { amount: "placeholder".into(), id: uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?,
            stamp: chrono::NaiveDateTime::parse_from_str("2025-01-02 03:04:05.123456789", "%Y-%m-%d %H:%M:%S%.f")?,
            note: Some("restored".into()) },
        amount: rust_decimal::Decimal::from_str_exact("12345678901234567890.123400")?, bytes: vec![0,255,42],
    };
    repo.update_async(&value).await?;
    conn.execute_batch(r#"CREATE TEMP TABLE Verified (N INTEGER CHECK (N = 1));
        INSERT INTO Verified SELECT COUNT(*) FROM "Typed Updates"
        WHERE "Record Id" = '12345678-1234-5678-9abc-def012345678' AND typeof("Record Id") = 'text'
        AND "Amount Text" = '12345678901234567890.123400' AND typeof("Amount Text") = 'text'
        AND "Stamp" = '2025-01-02 03:04:05.123456789' AND typeof("Stamp") = 'text'
        AND "Note" = 'restored' AND "Binary""Data" = X'00FF2A' AND typeof("Binary""Data") = 'blob';
        INSERT INTO Verified SELECT COUNT(*) FROM "Typed Updates"
        WHERE "Record Id" = '00000000-0000-0000-0000-000000000002' AND "Amount Text" = '2.00'
        AND "Stamp" = '2025-01-01 00:00:00' AND "Note" = 'sibling' AND "Binary""Data" = X'02';
        INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM "Typed Updates" HAVING N = 2);"#).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_update_conflict_policies_and_constraints_preserve_rows() -> anyhow::Result<()> {
    let mut constraints = Vec::new();
    for ddl in [
        "CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT UNIQUE ON CONFLICT REPLACE, Quantity INTEGER, Active INTEGER NOT NULL REFERENCES Allowed(Id), Note TEXT);",
        "CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT UNIQUE ON CONFLICT IGNORE, Quantity INTEGER, Active INTEGER NOT NULL REFERENCES Allowed(Id), Note TEXT);",
    ] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch("CREATE TABLE Allowed (Id INTEGER PRIMARY KEY); INSERT INTO Allowed VALUES (0), (1);").await?;
        conn.execute_batch(ddl).await?;
        conn.execute_batch("INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);").await?;
        let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
        let error = reader.update_async(&Record { name: "Second".into(), ..first() }).await.unwrap_err();
        constraints.push(error);
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
        let repo = GenericRepository::<Manual<6>>::new(DatabaseRef::Sqlite(conn.clone()));
        let error = repo.update_async(&Manual).await.unwrap_err();
        constraints.push(error);
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
        let repo = GenericRepository::<Manual<7>>::new(db);
        let error = repo.update_async(&Manual).await.unwrap_err();
        constraints.push(error);
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
        reader.update_async(&Record { name: "Valid".into(), ..first() }).await?;
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, vec![Record { name: "Valid".into(), ..first() }, second()]);
    }
    for constraint in &constraints {
        err_01a::assert_classified::<SqliteUpdateError>(constraint, "SQLite UPDATE constraint violation", &["UpdateRecords", "UPDATE OR ABORT", "UNIQUE constraint failed", "NOT NULL constraint failed", "FOREIGN KEY constraint failed"]);
    }
    Ok(())
}

#[test]
fn legacy_manual_update_keeps_sql_and_parameter_order() {
    for (style, p) in [(PlaceholderStyle::AtP, "@P"), (PlaceholderStyle::Dollar, "$")] {
        let (sql, params) = DefaultHook.build_update(style);
        assert_eq!(sql, format!("UPDATE UpdateRecords SET Name = {p}1, Quantity = {p}2, Active = {p}3, Note = {p}4 WHERE Id = {p}5"));
        assert_eq!(params, vec![SqlParam::Text("First".into()), SqlParam::I64(3), SqlParam::Bool(true),
            SqlParam::Text("original".into()), SqlParam::I32(7)]);
    }
    assert!(DefaultHook.sqlite_update_values().is_none());
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "CompositeUpdateRecords", sqlite)]
struct CompositeUpdateRecord {
    #[key(name = "PartA")]
    part_a: i32,
    #[key(name = "PartB")]
    part_b: String,
    #[column(name = "Label")]
    label: String,
}

fn pair(a: i32, b: &str, label: &str) -> CompositeUpdateRecord {
    CompositeUpdateRecord { part_a: a, part_b: b.into(), label: label.into() }
}

#[tokio::test]
async fn sqlite_update_composite_targets_full_key_and_never_assigns_key_parts() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("
        CREATE TABLE CompositeUpdateRecords (
            PartA INTEGER NOT NULL,
            PartB TEXT COLLATE BINARY NOT NULL,
            Label TEXT NOT NULL,
            PRIMARY KEY (PartA, PartB)
        ) WITHOUT ROWID;
        INSERT INTO CompositeUpdateRecords VALUES (7,'A','North'),(7,'O''Connor','South'),(17,'O''Connor','East');
        CREATE TRIGGER preserve_composite_key BEFORE UPDATE OF PartA, PartB ON CompositeUpdateRecords
        BEGIN SELECT RAISE(ABORT, 'key parts must not be assigned'); END;
    ").await?;
    let repo = GenericRepository::<CompositeUpdateRecord>::new(db);
    let changed = pair(7, "O'Connor", "Updated");
    let _: () = repo.update_async(&changed).await?;
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?, vec![pair(7,"A","North"),changed,pair(17,"O'Connor","East")]);
    // Preserve zero-match and repeated-update success semantics.
    let _: () = repo.update_async(&pair(7,"Missing","No insert")).await?;
    let _: () = repo.update_async(&pair(99,"O'Connor","No insert")).await?;
    let _: () = repo.update_async(&pair(7,"O'Connor","Updated")).await?;
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?, vec![pair(7,"A","North"),pair(7,"O'Connor","Updated"),pair(17,"O'Connor","East")]);
    Ok(())
}

#[derive(Debug)]
struct CompositeUpdateManual<const MODE: u8>;
impl<const MODE: u8> Entity for CompositeUpdateManual<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { CompositeUpdateRecord::table() }
}
impl<const MODE: u8> FromRowNamed for CompositeUpdateManual<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl<const MODE: u8> Validatable for CompositeUpdateManual<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl<const MODE: u8> Persistable for CompositeUpdateManual<MODE> {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("partb",SqlParam::Text("B".into())),("Label",SqlParam::Text("Manual".into())),("PARTA",SqlParam::I32(7))];
        match MODE {
            1 => { values.remove(0); }
            2 => { values.remove(2); }
            3 => values[0].1 = SqlParam::Null,
            4 => values[2].1 = SqlParam::Null,
            5 => values.push(("PartB",SqlParam::Text("A".into()))),
            6 => { values.remove(1); }
            7 => values.push(("LABEL",SqlParam::Text("Other".into()))),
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
async fn sqlite_update_composite_manual_requires_all_parts_and_nonempty_set() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeUpdateRecords (PartA INTEGER NOT NULL, PartB TEXT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY(PartA,PartB)) WITHOUT ROWID;
        INSERT INTO CompositeUpdateRecords VALUES (7,'A','North'),(7,'B','South'),(17,'B','East');
        CREATE TRIGGER preserve_keys BEFORE UPDATE OF PartA, PartB ON CompositeUpdateRecords BEGIN SELECT RAISE(ABORT,'key must not be assigned'); END;").await?;
    let reader = GenericRepository::<CompositeUpdateRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($mode:literal, $variant:ident) => {{
            let error = GenericRepository::<CompositeUpdateManual<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).update_async(&CompositeUpdateManual::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteUpdateError>(),Some(SqliteUpdateError::$variant)));
            let expected = match stringify!($variant) { "DuplicateColumn" => "SQLite UPDATE contains a duplicate column", "ExplicitKeyRequired" => "SQLite UPDATE requires explicit non-identity keys", "MappingNotEnabled" => "SQLite entity UPDATE mapping is not enabled", "MissingKeyValue" => "SQLite UPDATE requires a non-NULL bound key", "NoUpdateColumns" => "SQLite UPDATE has no writable columns", _ => unreachable!() };
            assert_eq!(error.to_string(),expected);
            assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")]);
        }}
    }
    reject!(1, MissingKeyValue);
    reject!(2, MissingKeyValue);
    reject!(3, MissingKeyValue);
    reject!(4, MissingKeyValue);
    reject!(5, DuplicateColumn);
    reject!(6, NoUpdateColumns);
    reject!(7, DuplicateColumn);
    GenericRepository::<CompositeUpdateManual<0>>::new(db).update_async(&CompositeUpdateManual::<0>).await?;
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","Manual"),pair(17,"B","East")]);
    Ok(())
}
#[derive(Debug)]
struct CompositeUpdateMetadata<const MODE: u8>;
impl<const MODE: u8> Entity for CompositeUpdateMetadata<MODE> {
    fn table() -> &'static rquery_orm::TableMeta {
        const fn key(column: &'static str, identity: bool, excluded: bool) -> rquery_orm::KeyMeta {
            rquery_orm::KeyMeta { column, is_identity: identity, ignore_in_update: excluded, ignore_in_insert: false }
        }
        const fn table(keys: &'static [rquery_orm::KeyMeta]) -> rquery_orm::TableMeta {
            rquery_orm::TableMeta { name:"CompositeUpdateRecords", schema:None, columns:&[], relations:&[], keys }
        }
        static DUP: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("parta",false,false)]);
        static EXACT: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartA",false,false)]);
        static FIRST_ID: rquery_orm::TableMeta = table(&[key("PartA",true,false),key("PartB",false,false)]);
        static FIRST_EX: rquery_orm::TableMeta = table(&[key("PartA",false,true),key("PartB",false,false)]);
        static IDENTITY: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartB",true,false)]);
        static EXCLUDED: rquery_orm::TableMeta = table(&[key("PartA",false,false),key("PartB",false,true)]);
        match MODE { 0 => &DUP, 1 => &IDENTITY, 2 => &EXCLUDED, 3 => &EXACT, 4 => &FIRST_ID, 5 => &FIRST_EX, _ => CompositeUpdateRecord::table() }
    }
}
impl<const MODE: u8> FromRowNamed for CompositeUpdateMetadata<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { MODE != 7 }
}
impl<const MODE: u8> Validatable for CompositeUpdateMetadata<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { if MODE == 8 { Err(vec!["invalid composite fixture".into()]) } else { Ok(()) } }
}
impl<const MODE: u8> Persistable for CompositeUpdateMetadata<MODE> {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> { if MODE == 6 { None } else { panic!("invalid metadata must reject before hook") } }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_update_composite_rejects_ambiguous_identity_and_excluded_metadata() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeUpdateRecords (PartA INTEGER NOT NULL, PartB TEXT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY(PartA,PartB)); INSERT INTO CompositeUpdateRecords VALUES (7,'A','North'),(7,'B','South'),(17,'B','East');").await?;
    let reader = GenericRepository::<CompositeUpdateRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($mode:literal, $variant:ident) => {{
            let error = GenericRepository::<CompositeUpdateMetadata<$mode>>::new(DatabaseRef::Sqlite(conn.clone())).update_async(&CompositeUpdateMetadata::<$mode>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteUpdateError>(),Some(SqliteUpdateError::$variant)));
            let expected = match stringify!($variant) { "DuplicateColumn" => "SQLite UPDATE contains a duplicate column", "ExplicitKeyRequired" => "SQLite UPDATE requires explicit non-identity keys", "MappingNotEnabled" => "SQLite entity UPDATE mapping is not enabled", "MissingKeyValue" => "SQLite UPDATE requires a non-NULL bound key", "NoUpdateColumns" => "SQLite UPDATE has no writable columns", _ => unreachable!() };
            assert_eq!(error.to_string(),expected);
            assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")]);
        }}
    }
    reject!(0, DuplicateColumn);
    reject!(1, ExplicitKeyRequired);
    reject!(2, ExplicitKeyRequired);
    reject!(3, DuplicateColumn);
    reject!(4, ExplicitKeyRequired);
    reject!(5, ExplicitKeyRequired);
    reject!(6, MappingNotEnabled);
    reject!(7, MappingNotEnabled);
    let error = GenericRepository::<CompositeUpdateMetadata<8>>::new(db).update_async(&CompositeUpdateMetadata::<8>).await.unwrap_err();
    assert_eq!(error.to_string(), "Entity validation failed");
    assert_eq!(error.downcast_ref::<rquery_orm::EntityValidationError>(), Some(&rquery_orm::EntityValidationError::Rejected));
    assert_eq!(reader.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")]);
    Ok(())
}

#[derive(Debug)]
struct TripleUpdate { last: Option<SqlParam> }
impl Entity for TripleUpdate {
    fn table() -> &'static rquery_orm::TableMeta {
        static META: rquery_orm::TableMeta = rquery_orm::TableMeta {
            name:"Triple Updates", schema:None, columns:&[], relations:&[],
            keys:&[
                rquery_orm::KeyMeta { column:"Part A",is_identity:false,ignore_in_update:false,ignore_in_insert:false },
                rquery_orm::KeyMeta { column:"Part B",is_identity:false,ignore_in_update:false,ignore_in_insert:false },
                rquery_orm::KeyMeta { column:"Part C",is_identity:false,ignore_in_update:false,ignore_in_insert:false },
            ],
        };
        &META
    }
}
impl FromRowNamed for TripleUpdate {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { panic!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for TripleUpdate {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl Persistable for TripleUpdate {
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        let mut values = vec![("Part B",SqlParam::Uuid(uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678").unwrap())),("New Label",SqlParam::Text("Updated".into())),("Part A",SqlParam::I32(7)),("New Quantity",SqlParam::I64(9000000001))];
        if let Some(last) = &self.last { values.insert(2,("Part C",last.clone())); }
        Some(values)
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_update_three_parts_and_multiple_sets_preserve_association() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Triple Updates" ("Part A" INTEGER NOT NULL,"Part B" TEXT NOT NULL,"Part C" TEXT NOT NULL,"New Label" TEXT NOT NULL,"New Quantity" INTEGER NOT NULL,PRIMARY KEY("Part A","Part B","Part C"));
        INSERT INTO "Triple Updates" VALUES (7,'12345678-1234-5678-9abc-def012345678','O''Connor','Target',1),(17,'12345678-1234-5678-9abc-def012345678','O''Connor','A sibling',2),(7,'00000000-0000-0000-0000-000000000002','O''Connor','B sibling',3),(7,'12345678-1234-5678-9abc-def012345678','Other','C sibling',4);
        CREATE TRIGGER preserve_three BEFORE UPDATE OF "Part A","Part B","Part C" ON "Triple Updates" BEGIN SELECT RAISE(ABORT,'key assignment'); END;
        CREATE TEMP TABLE Verified(N INTEGER CHECK(N=1));"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<TripleUpdate>::new(db);
    repo.update_async(&TripleUpdate {last:Some(SqlParam::Text("O'Connor".into()))}).await?;
    let check = r#"INSERT INTO Verified SELECT COUNT(*) FROM "Triple Updates" WHERE "Part A"=7 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part C"='O''Connor' AND "New Label"='Updated' AND "New Quantity"=9000000001;
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Updates" WHERE "Part A"=17 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part C"='O''Connor' AND "New Label"='A sibling' AND "New Quantity"=2;
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Updates" WHERE "Part A"=7 AND "Part B"='00000000-0000-0000-0000-000000000002' AND "Part C"='O''Connor' AND "New Label"='B sibling' AND "New Quantity"=3;
        INSERT INTO Verified SELECT COUNT(*) FROM "Triple Updates" WHERE "Part A"=7 AND "Part B"='12345678-1234-5678-9abc-def012345678' AND "Part C"='Other' AND "New Label"='C sibling' AND "New Quantity"=4;
        INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM "Triple Updates" HAVING N=4);"#;
    conn.execute_batch(check).await?;
    for last in [None,Some(SqlParam::Null)] {
        let error = repo.update_async(&TripleUpdate {last}).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteUpdateError>(),Some(SqliteUpdateError::MissingKeyValue)));
        conn.execute_batch(check).await?;
    }
    repo.update_async(&TripleUpdate {last:Some(SqlParam::Text("Missing".into()))}).await?;
    conn.execute_batch(check).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_update_composite_nonunique_reports_count_after_matching_writes() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeUpdateRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL);
        INSERT INTO CompositeUpdateRecords VALUES (7,'A','North'),(7,'B','South'),(7,'B','Duplicate'),(17,'B','East');").await?;
    let repo = GenericRepository::<CompositeUpdateRecord>::new(db);
    let error = repo.update_async(&pair(7,"B","Updated")).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteUpdateError>(),Some(SqliteUpdateError::AffectedRows)));
    assert_eq!(error.to_string(),"SQLite UPDATE affected more than one row");
    assert_eq!(repo.Select().OrderBy("PartA, PartB, Label").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","Updated"),pair(7,"B","Updated"),pair(17,"B","East")]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_composite_conflicts_and_trigger_ignore_preserve_rows() -> anyhow::Result<()> {
    let mut constraints = Vec::new();
    for policy in ["REPLACE","IGNORE"] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(&format!("CREATE TABLE CompositeUpdateRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL UNIQUE ON CONFLICT {policy},PRIMARY KEY(PartA,PartB));
            INSERT INTO CompositeUpdateRecords VALUES (7,'A','North'),(7,'B','South'),(17,'B','East');
            CREATE TRIGGER skip_update BEFORE UPDATE ON CompositeUpdateRecords WHEN OLD.PartA=7 AND OLD.PartB='B' AND NEW.Label='Skipped' BEGIN SELECT RAISE(IGNORE); END;")).await?;
        let repo = GenericRepository::<CompositeUpdateRecord>::new(db);
        repo.update_async(&pair(7,"B","Skipped")).await?;
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")]);
        let error = repo.update_async(&pair(7,"B","North")).await.unwrap_err();
        constraints.push(error);
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")]);
        repo.update_async(&pair(7,"B","Recovered")).await?;
        assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,vec![pair(7,"A","North"),pair(7,"B","Recovered"),pair(17,"B","East")]);
    }
    for constraint in &constraints {
        err_01a::assert_classified::<SqliteUpdateError>(constraint, "SQLite UPDATE constraint violation", &["CompositeUpdateRecords", "UPDATE OR ABORT", "UNIQUE constraint failed"]);
    }
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name="CompositeUpdateRecords",sqlite)]
struct CompositeExcludedFields {
    #[key(name="PartA")]
    a:i32,
    #[key(name="PartB")]
    b:String,
    #[column(name="Label")]
    label:String,
    #[column(name="Quantity",ignore_in_update)]
    quantity:i64,
    #[column(name="Note",ignore)]
    note:String,
}
#[tokio::test]
async fn sqlite_update_composite_derive_preserves_excluded_nonkeys() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeUpdateRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL,Quantity INTEGER NOT NULL,Note TEXT NOT NULL,PRIMARY KEY(PartA,PartB)); INSERT INTO CompositeUpdateRecords VALUES (7,'A','North',1,'A'),(7,'B','South',2,'B'),(17,'B','East',3,'C'); CREATE TEMP TABLE Verified(N INTEGER CHECK(N=1));").await?;
    let conn = conn.clone();
    GenericRepository::<CompositeExcludedFields>::new(db).update_async(&CompositeExcludedFields {a:7,b:"B".into(),label:"Updated".into(),quantity:99,note:"Ignored".into()}).await?;
    conn.execute_batch("INSERT INTO Verified SELECT COUNT(*) FROM CompositeUpdateRecords WHERE PartA=7 AND PartB='B' AND Label='Updated' AND Quantity=2 AND Note='B';
        INSERT INTO Verified SELECT COUNT(*) FROM CompositeUpdateRecords WHERE PartA=7 AND PartB='A' AND Label='North' AND Quantity=1 AND Note='A';
        INSERT INTO Verified SELECT COUNT(*) FROM CompositeUpdateRecords WHERE PartA=17 AND PartB='B' AND Label='East' AND Quantity=3 AND Note='C';
        INSERT INTO Verified SELECT COUNT(*) FROM (SELECT COUNT(*) AS N FROM CompositeUpdateRecords HAVING N=3);").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_update_composite_preserves_adjacent_terminal_boundaries() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeUpdateRecords(PartA INTEGER NOT NULL,PartB TEXT NOT NULL,Label TEXT NOT NULL,PRIMARY KEY(PartA,PartB));").await?;
    let repo = GenericRepository::<CompositeUpdateRecord>::new(db);
    for row in [pair(7,"A","North"),pair(7,"B","South"),pair(17,"B","East")] { repo.insert_async(&row).await?; }
    let changed = pair(7,"B","Updated");
    repo.update_async(&changed).await?;
    let expected = || vec![pair(7,"A","North"),pair(7,"B","Updated"),pair(17,"B","East")];
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err().to_string(),"SQLite key lookup requires exactly one primary key");
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    let error = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteDeleteError>(),Some(rquery_orm::SqliteDeleteError::ExplicitKeyRequired)));
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    let error = repo.insert_returning_id_async(&changed).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteInsertError>(),Some(rquery_orm::SqliteInsertError::GeneratedKeyRequired)));
    assert_eq!(repo.Select().OrderBy("PartA, PartB").to_list_async().await?,expected());
    Ok(())
}

// Ordinary local contention, using the existing explicit-INSERT fixture discipline.
#[tokio::test]
async fn sqlite_update_explicit_key_distinguishes_busy() -> anyhow::Result<()> {
    use std::time::Duration;
    use tokio::time::timeout;
    let limit = Duration::from_secs(15);
    struct Directory(std::path::PathBuf, bool);
    impl Directory {
        // A timed-out open or unconfirmed close may still own the database.
        // Keep the isolated fixture files, but release the owned path normally.
        fn retain_unsettled(&mut self) {
            self.1 = false;
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            if self.1 {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    let path = std::env::temp_dir().join(format!(
        "rquery-err01a-update-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
    ));
    std::fs::create_dir(&path)?;
    let mut dir = Directory(path, true);
    let path = dir.0.join("err01a-update.sqlite");
    let db = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => { dir.retain_unsettled(); return Err(error.into()); }
    };
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let changed = || Record { name: "ordinary-busy-value".into(), quantity: 8, ..first() };
    let controls: anyhow::Result<_> = async {
        timeout(limit, conn.execute_batch("CREATE TABLE UpdateRecords (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL, Quantity INTEGER NOT NULL, Active INTEGER NOT NULL, Note TEXT); INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);")).await??;
        timeout(limit, conn.execute_batch("PRAGMA busy_timeout=0;
            CREATE TEMP TABLE TimeoutCheck (N INTEGER NOT NULL CHECK(N=0));
            INSERT INTO TimeoutCheck SELECT timeout FROM pragma_busy_timeout;
            CREATE TEMP TABLE TimeoutCount (N INTEGER NOT NULL CHECK(N=1));
            INSERT INTO TimeoutCount SELECT count(*) FROM TimeoutCheck;")).await??;
        let repo = GenericRepository::<Record>::new(db);
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![first(), second()],
            "ERR-01a initial rows mismatch");
        // Independent ordinary repository-local lock, without mutation.
        let mut locker = rusqlite::Connection::open(&path)?;
        locker.busy_timeout(Duration::ZERO)?;
        let lock = locker.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let observed = timeout(limit, repo.update_async(&changed())).await;
        lock.rollback()?;
        drop(locker);
        let busy = observed?.err().ok_or_else(|| anyhow::anyhow!("contended UPDATE unexpectedly succeeded"))?;
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![first(), second()],
            "ERR-01a contended operation changed rows");
        // Explicit subsequent operation after independently released lock.
        timeout(limit, repo.update_async(&changed())).await??;
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![changed(), second()],
            "ERR-01a explicit post-release operation mismatch");
        Ok(busy)
    }.await;
    if let Err(error) = timeout(limit, conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        dir.retain_unsettled();
        return Err(error);
    }
    let busy = controls?;
    let reopened = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => { dir.retain_unsettled(); return Err(error.into()); }
    };
    let DatabaseRef::Sqlite(reopened_conn) = &reopened else { anyhow::bail!("expected SQLite"); };
    let reopened_conn = reopened_conn.clone();
    let reader = GenericRepository::<Record>::new(reopened);
    let persisted = timeout(limit, reader.Select().OrderBy("Id").to_list_async()).await;
    drop(reader);
    if let Err(error) = timeout(limit, reopened_conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        dir.retain_unsettled();
        return Err(error);
    }
    assert_eq!(persisted??, vec![changed(), second()]);
    std::fs::remove_dir_all(&dir.0)?;
    assert!(!dir.0.exists());
    eprintln!("ERR-01a UPDATE controls: bounded contention, exact rows, explicit post-release operation, reopen and cleanup completed");
    err_01a::assert_classified::<SqliteUpdateError>(&busy, "SQLite UPDATE database is busy",
        &["ordinary-busy-value", "UpdateRecords", "err01a-update.sqlite", "UPDATE OR ABORT", "database is locked"]);
    Ok(())
}
