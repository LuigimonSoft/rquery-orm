#[path = "support/err_01a.rs"]
mod err_01a;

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
    let constraint = repo.delete_by_key_async(SqlParam::I32(7)).await.unwrap_err();
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    repo.delete_by_key_async(SqlParam::I32(17)).await?;
    let mut expected = all_rows();
    expected.remove(1);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, expected);
    conn.close().await?;
    let error = repo.delete_by_key_async(SqlParam::I32(71)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    err_01a::assert_classified::<SqliteDeleteError>(&constraint, "SQLite DELETE constraint violation", &["DeleteRecords", "DELETE FROM", "FOREIGN KEY constraint failed"]);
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

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Children", sqlite)]
struct Child {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "ParentId")]
    parent_id: i32,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_cascade_counts_only_direct_parent_and_preserves_unrelated_rows() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
        CREATE TABLE Children (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES DeleteRecords(Id) ON DELETE CASCADE, Label TEXT NOT NULL);
        INSERT INTO Children VALUES (1, 7, 'North'), (2, 7, 'South'), (3, 17, 'East'), (4, 71, 'West');").await?;
    let children = GenericRepository::<Child>::new(DatabaseRef::Sqlite(conn.clone()));
    let repo = GenericRepository::<Record>::new(db);
    for _ in 0..2 {
        repo.delete_by_key_async(SqlParam::I32(7)).await?;
        assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
        assert_eq!(children.Select().OrderBy("Id").to_list_async().await?, vec![
            Child { id: 3, parent_id: 17, label: "East".into() },
            Child { id: 4, parent_id: 71, label: "West".into() },
        ]);
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_trigger_ignore_returns_success_without_removing_target() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
        CREATE TRIGGER skip_delete BEFORE DELETE ON DeleteRecords WHEN OLD.Id = 7 BEGIN SELECT RAISE(IGNORE); END;").await?;
    let repo = GenericRepository::<Record>::new(db);
    for _ in 0..2 {
        repo.delete_by_key_async(SqlParam::I32(7)).await?;
        assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_uses_sqlite_integer_affinity() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_key_async(SqlParam::Text("7".into())).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

// Manual metadata supplies an embedded quote in the key identifier while
// keeping the legacy derive's identifier-dependent builders out of scope.
#[derive(Debug)]
struct QuotedManual;
use rquery_orm::{FromRowNamed, Persistable, PlaceholderStyle, TableMeta, KeyMeta, Validatable};
impl Entity for QuotedManual {
    fn table() -> &'static TableMeta {
        static TABLE: TableMeta = TableMeta {
            name: "Quoted Records",
            schema: None,
            columns: &[],
            keys: &[KeyMeta { column: "Record\" Id", is_identity: false, ignore_in_update: false, ignore_in_insert: false }],
            relations: &[],
        };
        &TABLE
    }
}
impl FromRowNamed for QuotedManual {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl Validatable for QuotedManual {
    fn validate(&self) -> Result<(), Vec<String>> { Err(vec!["not an entity operation".into()]) }
}
impl Persistable for QuotedManual {
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

#[tokio::test]
async fn sqlite_delete_uuid_and_quoted_identifiers_without_persistence_hooks() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Quoted Records" ("Record"" Id" TEXT PRIMARY KEY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO "Quoted Records" VALUES ('12345678-1234-5678-9abc-def012345678', 'Target'),
        ('00000000-0000-0000-0000-000000000002', 'Sibling');"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<QuotedManual>::new(db);
    repo.delete_by_key_async(SqlParam::Uuid(uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?)).await?;
    conn.execute_batch(r#"CREATE TEMP TABLE Verified (N INTEGER CHECK (N = 1));
        INSERT INTO Verified SELECT COUNT(*) FROM "Quoted Records";
        INSERT INTO Verified SELECT COUNT(*) FROM "Quoted Records"
        WHERE "Record"" Id" = '00000000-0000-0000-0000-000000000002' AND Label = 'Sibling' AND typeof("Record"" Id") = 'text';"#).await?;
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "DeleteRecords", sqlite)]
struct ExcludedRecord {
    #[key(name = "Id", ignore_in_insert, ignore_in_update)]
    id: i32,
    #[column(name = "Label", ignore_in_delete)]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_by_key_uses_metadata_not_entity_builder_or_exclusions() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE DeleteRecords (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL, Quantity INTEGER NOT NULL);
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    let reader = GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone()));
    let repo = GenericRepository::<ExcludedRecord>::new(db);
    let error = repo.delete_by_entity_async(&ExcludedRecord { id: 7, label: "First".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteDeleteError>(), Some(SqliteDeleteError::ExplicitKeyRequired)));
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, all_rows());
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[test]
fn legacy_delete_by_key_builder_preserves_first_key_and_parameter_style() {
    for (style, placeholder) in [(PlaceholderStyle::AtP, "@P1"), (PlaceholderStyle::Dollar, "$1")] {
        let (sql, params) = Record::build_delete_by_key(SqlParam::I32(7), style);
        assert_eq!(sql, format!("DELETE FROM DeleteRecords WHERE Id = {placeholder}"));
        assert_eq!(params, vec![SqlParam::I32(7)]);
        let (sql, params) = CompositeRecord::build_delete_by_key(SqlParam::I32(7), style);
        assert_eq!(sql, format!("DELETE FROM DeleteRecords WHERE Id = {placeholder}"));
        assert_eq!(params, vec![SqlParam::I32(7)]);
    }
}

// Ordinary local contention, using the existing explicit-INSERT fixture discipline.
#[tokio::test]
async fn sqlite_delete_explicit_key_distinguishes_busy() -> anyhow::Result<()> {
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
        "rquery-err01a-delete-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
    ));
    std::fs::create_dir(&path)?;
    let mut dir = Directory(path, true);
    let path = dir.0.join("err01a-delete.sqlite");
    let db = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => { dir.retain_unsettled(); return Err(error.into()); }
    };
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let target = || TextRecord { code: "ordinary-busy-key".into(), label: "Target".into() };
    let sibling = || TextRecord { code: "other".into(), label: "Sibling".into() };
    let controls: anyhow::Result<_> = async {
        timeout(limit, conn.execute_batch("CREATE TABLE DeleteTexts (Code TEXT PRIMARY KEY, Label TEXT NOT NULL); INSERT INTO DeleteTexts VALUES ('ordinary-busy-key', 'Target'), ('other', 'Sibling');")).await??;
        timeout(limit, conn.execute_batch("PRAGMA busy_timeout=0;
            CREATE TEMP TABLE TimeoutCheck (N INTEGER NOT NULL CHECK(N=0));
            INSERT INTO TimeoutCheck SELECT timeout FROM pragma_busy_timeout;
            CREATE TEMP TABLE TimeoutCount (N INTEGER NOT NULL CHECK(N=1));
            INSERT INTO TimeoutCount SELECT count(*) FROM TimeoutCheck;")).await??;
        let repo = GenericRepository::<TextRecord>::new(db);
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Code").to_list_async()).await?? == vec![target(), sibling()],
            "ERR-01a initial rows mismatch");
        // Independent ordinary repository-local lock, without mutation.
        let mut locker = rusqlite::Connection::open(&path)?;
        locker.busy_timeout(Duration::ZERO)?;
        let lock = locker.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let observed = timeout(limit, repo.delete_by_key_async(SqlParam::Text("ordinary-busy-key".into()))).await;
        lock.rollback()?;
        drop(locker);
        let busy = observed?.err().ok_or_else(|| anyhow::anyhow!("contended DELETE unexpectedly succeeded"))?;
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Code").to_list_async()).await?? == vec![target(), sibling()],
            "ERR-01a contended operation changed rows");
        // Explicit subsequent operation after independently released lock.
        timeout(limit, repo.delete_by_key_async(SqlParam::Text("ordinary-busy-key".into()))).await??;
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Code").to_list_async()).await?? == vec![sibling()],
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
    let reader = GenericRepository::<TextRecord>::new(reopened);
    let persisted = timeout(limit, reader.Select().OrderBy("Code").to_list_async()).await;
    drop(reader);
    if let Err(error) = timeout(limit, reopened_conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        dir.retain_unsettled();
        return Err(error);
    }
    assert_eq!(persisted??, vec![sibling()]);
    std::fs::remove_dir_all(&dir.0)?;
    assert!(!dir.0.exists());
    eprintln!("ERR-01a DELETE controls: bounded contention, exact rows, explicit post-release operation, reopen and cleanup completed");
    err_01a::assert_classified::<SqliteDeleteError>(&busy, "SQLite DELETE database is busy",
        &["ordinary-busy-key", "DeleteTexts", "err01a-delete.sqlite", "DELETE FROM", "database is locked"]);
    Ok(())
}
