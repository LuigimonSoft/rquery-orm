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
    let unique_error = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Seed".into(), quantity: 9 }).await.unwrap_err();
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed()]);
    let id = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Valid".into(), quantity: 9 }).await?;
    assert_eq!(id, 3_000_000_001);
    let check_error = repo.insert_returning_id_async(&GeneratedRecord { id: -2, label: "Invalid".into(), quantity: 0 }).await.unwrap_err();
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed(), GeneratedRecord { id, label: "Valid".into(), quantity: 9 }]);
    let next = repo.insert_returning_id_async(&GeneratedRecord { id: -3, label: "Recovery".into(), quantity: 12 }).await?;
    assert_eq!(next, 3_000_000_002);
    assert_eq!(repo.get_by_key_async(SqlParam::I64(next)).await?, Some(GeneratedRecord { id: next, label: "Recovery".into(), quantity: 12 }));
    // Complete both calls and their state/recovery controls before comparing categories.
    let mut accepted = 0;
    for (case, error) in [("C01_UNIQUE", unique_error), ("C02_CHECK", check_error)] {
        let disposition = match (error.downcast_ref::<SqliteInsertError>(), error.to_string().as_str(), error.chain().count()) {
            (Some(SqliteInsertError::ConstraintViolation), "SQLite INSERT constraint violation", 1) => {
                accepted += 1;
                "EXPECTED_CONSTRAINT"
            }
            (Some(SqliteInsertError::Execute), "SQLite INSERT execution failed", 1) => "HISTORICAL_EXECUTE",
            _ => "UNCLASSIFIED",
        };
        eprintln!("ERR-01c {case} {disposition} STATE_RECOVERY_VERIFIED");
    }
    assert_eq!(accepted, 2, "ERR-01c C01-C02 expected constraint categories");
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

#[tokio::test]
async fn sqlite_generated_insert_accepts_real_column_shadowing_rowid() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("ALTER TABLE GeneratedRecords ADD COLUMN rowid TEXT;").await?;
    let conn = conn.clone();
    let id = GenericRepository::<ManualGenerated>::new(db).insert_returning_id_async(&ManualGenerated { supplied: Some(("ROWID", SqlParam::Text("ordinary".into()))) }).await?;
    assert_eq!(id, 3_000_000_001);
    conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=1)); INSERT INTO Verified SELECT COUNT(*) FROM GeneratedRecords WHERE Id=3000000001 AND rowid='ordinary' AND Label='Ordinary';").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_schema_resolution() -> anyhow::Result<()> {
    for ddl in [
        "CREATE VIEW GeneratedRecords AS SELECT 1 AS Id, 'Seed' AS Label, 3 AS Quantity;",
        "CREATE VIRTUAL TABLE GeneratedRecords USING fts5(Label, Quantity);",
        "CREATE TABLE GeneratedRecords (Id INTEGER, Label TEXT, Quantity INTEGER);",
        "CREATE TABLE GeneratedRecords (Other INTEGER PRIMARY KEY, Id INTEGER, Label TEXT, Quantity INTEGER);",
        "CREATE TABLE GeneratedRecords (Id INTEGER, Label TEXT, Quantity INTEGER, PRIMARY KEY(Id,Label));",
        "",
    ] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(ddl).await?;
        let conn = conn.clone();
        let repo = GenericRepository::<GeneratedRecord>::new(db);
        let error = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Ordinary".into(), quantity: 1 }).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::GeneratedKeyRequired)));
        if !ddl.is_empty() && !ddl.starts_with("CREATE VIEW") {
            conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=0)); INSERT INTO Verified SELECT COUNT(*) FROM GeneratedRecords;").await?;
        }
    }
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TEMP VIEW GeneratedRecords AS SELECT * FROM main.GeneratedRecords;").await?;
    let conn = conn.clone();
    let repo = GenericRepository::<GeneratedRecord>::new(db);
    let input = GeneratedRecord { id: -1, label: "Ordinary".into(), quantity: 1 };
    assert!(matches!(repo.insert_returning_id_async(&input).await.unwrap_err().downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::GeneratedKeyRequired)));
    conn.execute_batch("DROP VIEW temp.GeneratedRecords; CREATE TEMP TABLE GeneratedRecords (Id INTEGER PRIMARY KEY AUTOINCREMENT, Label TEXT, Quantity INTEGER);").await?;
    assert_eq!(repo.insert_returning_id_async(&input).await?, 1);
    conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=1)); INSERT INTO Verified SELECT COUNT(*) FROM temp.GeneratedRecords WHERE Id=1 AND Label='Ordinary'; INSERT INTO Verified SELECT COUNT(*) FROM main.GeneratedRecords; INSERT INTO Verified SELECT COUNT(*) FROM main.GeneratedRecords WHERE Id=3000000000; DROP TABLE temp.GeneratedRecords;").await?;
    assert_eq!(repo.insert_returning_id_async(&input).await?, 3_000_000_001);
    Ok(())
}

#[derive(Debug)]
struct ManualMode<const MODE: u8>;
impl<const MODE: u8> Entity for ManualMode<MODE> {
    fn table() -> &'static rquery_orm::TableMeta { GeneratedRecord::table() }
}
impl<const MODE: u8> FromRowNamed for ManualMode<MODE> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { MODE != 3 }
}
impl<const MODE: u8> Validatable for ManualMode<MODE> {
    fn validate(&self) -> Result<(), Vec<String>> { if MODE == 4 { Err(vec!["private fixture".into()]) } else { Ok(()) } }
}
impl<const MODE: u8> Persistable for ManualMode<MODE> {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        match MODE {
            0 => None,
            1 => Some(vec![("Label", SqlParam::Text("One".into())), ("label", SqlParam::Text("Two".into()))]),
            2 => Some(vec![("MissingColumn", SqlParam::I64(1))]),
            _ => panic!("not used"),
        }
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}

#[tokio::test]
async fn sqlite_generated_insert_manual_errors_are_redacted() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<GeneratedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    macro_rules! reject {
        ($n:literal,$variant:ident,$msg:literal) => {{
            let error = GenericRepository::<ManualMode<$n>>::new(DatabaseRef::Sqlite(conn.clone())).insert_returning_id_async(&ManualMode::<$n>).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::$variant)));
            assert_eq!(error.to_string(), $msg);
            assert_eq!(reader.Select().to_list_async().await?, vec![seed()]);
        }}
    }
    reject!(0,MappingNotEnabled,"SQLite entity INSERT mapping is not enabled");
    reject!(1,DuplicateColumn,"SQLite INSERT contains a duplicate column");
    reject!(2,Prepare,"SQLite INSERT preparation failed");
    reject!(3,MappingNotEnabled,"SQLite entity INSERT mapping is not enabled");
    reject!(4,Validation,"SQLite generated-key INSERT validation failed");
    conn.close().await?;
    let error = reader.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Ordinary".into(), quantity: 1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::SqliteBatchError>(), Some(rquery_orm::SqliteBatchError::Unusable)));
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_concurrent_clones_and_file_reopen() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("rquery-generated-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    std::fs::create_dir(&dir)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let _cleanup = Cleanup(dir.clone());
    let path = dir.join("records.sqlite");
    let db = connect_sqlite(&path).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE GeneratedRecords (Id INTEGER PRIMARY KEY, Label TEXT UNIQUE, Quantity INTEGER);").await?;
    let conn = conn.clone();
    let repo = GenericRepository::<GeneratedRecord>::new(db);
    let mut tasks = Vec::new();
    for n in 1..=8 {
        let repo = repo.clone();
        tasks.push(tokio::spawn(async move {
            let label = format!("Record {n}");
            let id = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: label.clone(), quantity: n }).await?;
            Ok::<_, anyhow::Error>(GeneratedRecord { id, label, quantity: n })
        }));
    }
    let mut expected = Vec::new();
    for task in tasks { expected.push(task.await??); }
    expected.sort_by_key(|row| row.id);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, expected);
    conn.close().await?;
    let db = connect_sqlite(&path).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    assert_eq!(GenericRepository::<GeneratedRecord>::new(db).Select().OrderBy("Id").to_list_async().await?, expected);
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_direct_returning_and_after_triggers() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE Audit (Id INTEGER PRIMARY KEY, ParentId INTEGER); INSERT INTO Audit VALUES(90,0);
        CREATE TRIGGER audit_insert AFTER INSERT ON GeneratedRecords BEGIN INSERT INTO Audit(ParentId) VALUES(NEW.Id); END;
        CREATE TRIGGER remove_insert AFTER INSERT ON GeneratedRecords WHEN NEW.Label='Removed' BEGIN DELETE FROM GeneratedRecords WHERE Id=NEW.Id; END;").await?;
    let conn = conn.clone();
    let repo = GenericRepository::<GeneratedRecord>::new(db);
    let id = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Ordinary".into(), quantity: 1 }).await?;
    assert_eq!(id, 3_000_000_001);
    let removed = repo.insert_returning_id_async(&GeneratedRecord { id: -1, label: "Removed".into(), quantity: 1 }).await?;
    assert_eq!(removed, 3_000_000_002);
    assert_eq!(repo.get_by_key_async(SqlParam::I64(removed)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![seed(), GeneratedRecord { id, label: "Ordinary".into(), quantity: 1 }]);
    conn.execute_batch("CREATE TEMP TABLE Verified (N INTEGER CHECK(N=2)); INSERT INTO Verified SELECT COUNT(*) FROM Audit WHERE ParentId IN (3000000001,3000000002);").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_generated_insert_overrides_conflict_policies_and_fk() -> anyhow::Result<()> {
    let mut errors = Vec::new();
    for (policy, unique_case, fk_case) in [("REPLACE", "C03_REPLACE_UNIQUE", "C04_REPLACE_FK"),
        ("IGNORE", "C05_IGNORE_UNIQUE", "C06_IGNORE_FK")] {
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(&format!("CREATE TABLE Allowed (N INTEGER PRIMARY KEY); INSERT INTO Allowed VALUES(3),(9);
            CREATE TABLE GeneratedRecords (Id INTEGER PRIMARY KEY, Label TEXT UNIQUE ON CONFLICT {policy}, Quantity INTEGER REFERENCES Allowed(N));
            INSERT INTO GeneratedRecords VALUES(3000000000,'Seed',3);")).await?;
        let repo = GenericRepository::<GeneratedRecord>::new(db);
        for (case, label, quantity) in [(unique_case,"Seed",9),(fk_case,"Other",99)] {
            let error = repo.insert_returning_id_async(&GeneratedRecord { id:-1,label:label.into(),quantity }).await.unwrap_err();
            assert_eq!(repo.Select().to_list_async().await?,vec![seed()]);
            errors.push((case, error));
        }
        assert_eq!(repo.insert_returning_id_async(&GeneratedRecord { id:-1,label:"Other".into(),quantity:9 }).await?,3_000_000_001);
    }
    // Both policies must finish their existing state and next-ID controls first.
    assert_eq!(errors.len(), 4);
    let mut accepted = 0;
    for (case, error) in errors {
        let disposition = match (error.downcast_ref::<SqliteInsertError>(), error.to_string().as_str(), error.chain().count()) {
            (Some(SqliteInsertError::ConstraintViolation), "SQLite INSERT constraint violation", 1) => {
                accepted += 1;
                "EXPECTED_CONSTRAINT"
            }
            (Some(SqliteInsertError::Execute), "SQLite INSERT execution failed", 1) => "HISTORICAL_EXECUTE",
            _ => "UNCLASSIFIED",
        };
        eprintln!("ERR-01c {case} {disposition} STATE_RECOVERY_VERIFIED");
    }
    assert_eq!(accepted, 4, "ERR-01c C03-C06 expected constraint categories");
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "GeneratedRecords", sqlite)]
struct KeylessGenerated {
    #[column(name = "Label")]
    label: String,
}
#[derive(Entity, Debug)]
#[table(name = "GeneratedRecords", sqlite)]
struct CompositeGenerated {
    #[key(name = "Id", is_identity = true)]
    id: i64,
    #[key(name = "Quantity")]
    quantity: i64,
}
#[tokio::test]
async fn sqlite_generated_insert_rejects_keyless_and_composite_metadata() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let reader = GenericRepository::<GeneratedRecord>::new(DatabaseRef::Sqlite(conn.clone()));
    let error = GenericRepository::<KeylessGenerated>::new(DatabaseRef::Sqlite(conn.clone())).insert_returning_id_async(&KeylessGenerated { label:"Ordinary".into() }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::GeneratedKeyRequired)));
    assert_eq!(reader.Select().to_list_async().await?,vec![seed()]);
    let error = GenericRepository::<CompositeGenerated>::new(db).insert_returning_id_async(&CompositeGenerated { id:-1,quantity:1 }).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::GeneratedKeyRequired)));
    assert_eq!(reader.Select().to_list_async().await?,vec![seed()]);
    Ok(())
}

#[derive(Debug)]
struct QuotedGenerated<const EMPTY: bool>;
impl<const EMPTY: bool> Entity for QuotedGenerated<EMPTY> {
    fn table() -> &'static rquery_orm::TableMeta {
        static META: rquery_orm::TableMeta = rquery_orm::TableMeta {
            name: "Generated \" Records", schema: None, columns: &[], relations: &[],
            keys: &[rquery_orm::KeyMeta { column: "Record \" Id", is_identity: true, ignore_in_update: false, ignore_in_insert: false }],
        };
        &META
    }
}
impl<const EMPTY: bool> FromRowNamed for QuotedGenerated<EMPTY> {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn supports_sqlite() -> bool { true }
}
impl<const EMPTY: bool> Validatable for QuotedGenerated<EMPTY> {
    fn validate(&self) -> Result<(), Vec<String>> { Ok(()) }
}
impl<const EMPTY: bool> Persistable for QuotedGenerated<EMPTY> {
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        if EMPTY { return Some(vec![]); }
        Some(vec![
            ("Amount", SqlParam::Decimal("12345678901234567890.123400".parse().unwrap())),
            ("Guid", SqlParam::Uuid(uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678").unwrap())),
            ("Binary\" Data", SqlParam::Bytes(vec![0,255,42])),
            ("Stamp", SqlParam::DateTime(chrono::NaiveDateTime::parse_from_str("2025-01-02 03:04:05.123456789","%Y-%m-%d %H:%M:%S%.f").unwrap())),
        ])
    }
    fn build_insert(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { panic!("not used") }
}
#[tokio::test]
async fn sqlite_generated_insert_manual_quoted_typed_and_default_values() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(r#"CREATE TABLE "Generated "" Records" ("Record "" Id" INTEGER PRIMARY KEY AUTOINCREMENT, Amount TEXT, Guid TEXT, "Binary"" Data" BLOB, Stamp TEXT, Label TEXT DEFAULT 'Default');"#).await?;
    let conn = conn.clone();
    let repo = GenericRepository::<QuotedGenerated<false>>::new(db);
    assert_eq!(repo.insert_returning_id_async(&QuotedGenerated::<false>).await?,1);
    let repo = GenericRepository::<QuotedGenerated<true>>::new(DatabaseRef::Sqlite(conn.clone()));
    assert_eq!(repo.insert_returning_id_async(&QuotedGenerated::<true>).await?,2);
    conn.execute_batch(r#"CREATE TEMP TABLE Verified (N INTEGER CHECK(N=1));
        INSERT INTO Verified SELECT COUNT(*) FROM "Generated "" Records" WHERE "Record "" Id"=1 AND Amount='12345678901234567890.123400' AND typeof(Amount)='text' AND Guid='12345678-1234-5678-9abc-def012345678' AND "Binary"" Data"=X'00FF2A' AND Stamp='2025-01-02 03:04:05.123456789' AND Label='Default';
        INSERT INTO Verified SELECT COUNT(*) FROM "Generated "" Records" WHERE "Record "" Id"=2 AND Amount IS NULL AND Guid IS NULL AND "Binary"" Data" IS NULL AND Stamp IS NULL AND Label='Default';
        INSERT INTO Verified SELECT COUNT(*)-1 FROM "Generated "" Records";"#).await?;
    Ok(())
}


// Characterize the existing generated-key terminal under ordinary local contention.
// This is the current stage-error contract, not a new Busy/Constraint category.
#[tokio::test]
async fn sqlite_generated_insert_contention_preserves_stage_and_identity() -> anyhow::Result<()> {
    use std::time::Duration;
    use tokio::time::timeout;

    let limit = Duration::from_secs(15);
    struct Directory(std::path::PathBuf, bool);
    impl Directory {
        // An unsettled open or close may still own the database file.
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
        "rquery-err01b-generated-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
    ));
    std::fs::create_dir(&path)?;
    let mut dir = Directory(path, true);
    let path = dir.0.join("err01b-generated.sqlite");
    let db = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => {
            dir.retain_unsettled();
            return Err(error.into());
        }
    };
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let input = GeneratedRecord { id: -1, label: "Contended".into(), quantity: 9 };
    let generated = || GeneratedRecord { id: 3_000_000_001, label: "Contended".into(), quantity: 9 };
    let controls: anyhow::Result<_> = async {
        timeout(limit, conn.execute_batch("CREATE TABLE GeneratedRecords (
            Id INTEGER PRIMARY KEY,
            Label TEXT NOT NULL UNIQUE,
            Quantity INTEGER NOT NULL CHECK (Quantity > 0)
        );
        INSERT INTO GeneratedRecords VALUES (3000000000, 'Seed', 3);")).await??;
        timeout(limit, conn.execute_batch("PRAGMA busy_timeout=0;
            CREATE TEMP TABLE TimeoutCheck (N INTEGER NOT NULL CHECK(N=0));
            INSERT INTO TimeoutCheck SELECT timeout FROM pragma_busy_timeout;
            CREATE TEMP TABLE TimeoutCount (N INTEGER NOT NULL CHECK(N=1));
            INSERT INTO TimeoutCount SELECT count(*) FROM TimeoutCheck;")).await??;
        let repo = GenericRepository::<GeneratedRecord>::new(db);
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![seed()],
            "ERR-01b initial rows mismatch");
        // A separate normal local transaction reserves the writer, without mutation.
        let mut locker = rusqlite::Connection::open(&path)?;
        locker.busy_timeout(Duration::ZERO)?;
        let lock = locker.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let observed = timeout(limit, repo.insert_returning_id_async(&input)).await;
        lock.rollback()?;
        drop(locker);
        let error = observed?.err().ok_or_else(|| anyhow::anyhow!("contended generated INSERT unexpectedly returned an identity"))?;
        anyhow::ensure!(input.id == -1, "ERR-01b contended input identity changed");
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![seed()],
            "ERR-01b contended operation changed rows");
        // Independent explicit operation after release, not an automatic retry.
        let id = timeout(limit, repo.insert_returning_id_async(&input)).await??;
        anyhow::ensure!(id == 3_000_000_001 && input.id == -1,
            "ERR-01b post-release generated identity mismatch");
        anyhow::ensure!(timeout(limit, repo.Select().OrderBy("Id").to_list_async()).await?? == vec![seed(), generated()],
            "ERR-01b post-release rows mismatch");
        Ok(error)
    }.await;
    if let Err(error) = timeout(limit, conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        dir.retain_unsettled();
        return Err(error);
    }
    let error = controls?;
    let reopened = match timeout(limit, connect_sqlite(&path)).await {
        Ok(result) => result?,
        Err(error) => {
            dir.retain_unsettled();
            return Err(error.into());
        }
    };
    let DatabaseRef::Sqlite(reopened_conn) = &reopened else { anyhow::bail!("expected SQLite"); };
    let reopened_conn = reopened_conn.clone();
    let reader = GenericRepository::<GeneratedRecord>::new(reopened);
    let persisted = timeout(limit, reader.Select().OrderBy("Id").to_list_async()).await;
    drop(reader);
    if let Err(error) = timeout(limit, reopened_conn.close()).await.map_err(anyhow::Error::from).and_then(|result| result) {
        dir.retain_unsettled();
        return Err(error);
    }
    assert_eq!(persisted??, vec![seed(), generated()]);
    std::fs::remove_dir_all(&dir.0)?;
    assert!(!dir.0.exists());

    // A normal writer reservation should leave the eligibility reads available
    // and reject the generated INSERT at execution. A different stage is a
    // characterization mismatch, not proof of a new category.
    let disposition = match (error.downcast_ref::<SqliteInsertError>(), error.to_string().as_str(), error.chain().count()) {
        (Some(SqliteInsertError::Busy), "SQLite INSERT database is busy", 1) => "EXPECTED_BUSY",
        (Some(SqliteInsertError::Execute), "SQLite INSERT execution failed", 1) => "HISTORICAL_EXECUTE",
        (Some(SqliteInsertError::GeneratedKeyRequired), _, _) => "UNCLASSIFIED_ELIGIBILITY",
        (Some(SqliteInsertError::Prepare), _, _) => "UNCLASSIFIED_PREPARE",
        _ => "UNCLASSIFIED",
    };
    eprintln!("ERR-01c B01_CONTENTION {disposition} STATE_RECOVERY_REOPEN_CLEANUP_VERIFIED");
    assert_eq!(disposition, "EXPECTED_BUSY", "ERR-01c B01 expected busy category");
    Ok(())
}
