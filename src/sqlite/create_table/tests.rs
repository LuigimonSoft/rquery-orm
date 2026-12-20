use super::*;
use rusqlite::{params, Connection, OpenFlags};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TestFile(PathBuf);

impl TestFile {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        loop {
            let path = std::env::temp_dir().join(format!(
                "rquery-create-table-{}-{}-{}.sqlite",
                std::process::id(), stamp, NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    drop(file);
                    return Self(path);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot reserve SQLite fixture: {error}"),
            }
        }
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let result = fs::remove_file(&self.0);
        if !std::thread::panicking() {
            result.expect("remove closed SQLite fixture");
        }
    }
}

fn fixture() -> CreateTable<'static> {
    CreateTable {
        name: "select \"table\"",
        columns: vec![
            Column { name: "order", kind: ColumnType::Integer, nullable: false },
            Column { name: "display name", kind: ColumnType::Text, nullable: false },
            Column { name: "note\"text", kind: ColumnType::Text, nullable: true },
        ],
    }
}

#[test]
fn generated_create_table_persists_exact_schema_and_rows() {
    let file = TestFile::new();
    let ddl = render(&fixture()).expect("render valid typed CREATE TABLE");
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
    let mut conn = Connection::open_with_flags(&file.0, flags).unwrap();
    conn.execute(&ddl, []).unwrap();
    let count: i64 = conn.query_row(
        "SELECT count(*) FROM main.sqlite_schema WHERE type = 'table' AND name = ?1",
        ["select \"table\""], |row| row.get(0)
    ).unwrap();
    assert_eq!(count, 1);
    {
        let mut stmt = conn.prepare(
            "SELECT cid, name, type, \"notnull\" FROM pragma_table_info(?1, 'main') ORDER BY cid"
        ).unwrap();
        let schema = stmt.query_map(["select \"table\""], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?,
                row.get::<_, String>(2)?, row.get::<_, i64>(3)?))
        }).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(schema, vec![
            (0, "order".into(), "INTEGER".into(), 1),
            (1, "display name".into(), "TEXT".into(), 1),
            (2, "note\"text".into(), "TEXT".into(), 0),
        ]);
    }
    let tx = conn.transaction().unwrap();
    let insert = "INSERT INTO main.\"select \"\"table\"\"\" VALUES (?1, ?2, ?3)";
    tx.execute(insert, params![2_i64, "O'Brien", None::<&str>]).unwrap();
    tx.execute(insert, params![1_i64, "alpha", Some("literal; --")]).unwrap();
    tx.commit().unwrap();
    conn.close().unwrap();
    let conn = Connection::open_with_flags(&file.0, flags).unwrap();
    {
        let mut stmt = conn.prepare(
            "SELECT \"order\", \"display name\", \"note\"\"text\" FROM main.\"select \"\"table\"\"\" ORDER BY \"order\""
        ).unwrap();
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        }).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(rows, vec![
            (1, "alpha".into(), Some("literal; --".into())),
            (2, "O'Brien".into(), None),
        ]);
    }
    conn.close().unwrap();
}

#[test]
fn rendering_is_deterministic() {
    let table = fixture();
    let expected = "CREATE TABLE main.\"select \"\"table\"\"\" (\"order\" INTEGER NOT NULL, \"display name\" TEXT NOT NULL, \"note\"\"text\" TEXT);";
    assert_eq!(render(&table).unwrap(), expected);
    assert_eq!(render(&table).unwrap(), expected);
}

#[test]
fn rejects_invalid_identifiers_and_empty_columns() {
    for (name, error) in [("", RenderError::EmptyIdentifier), ("a\0b", RenderError::NulIdentifier)] {
        let mut table = fixture();
        table.name = name;
        assert_eq!(render(&table), Err(error));
    }
    for (name, error) in [("", RenderError::EmptyIdentifier), ("a\0b", RenderError::NulIdentifier)] {
        let mut table = fixture();
        table.columns[0].name = name;
        assert_eq!(render(&table), Err(error));
    }
    let mut table = fixture();
    table.columns.clear();
    assert_eq!(render(&table), Err(RenderError::EmptyColumns));
}

#[test]
fn duplicate_columns_follow_sqlite_ascii_comparison() {
    let mut table = fixture();
    table.columns[1].name = "ORDER";
    assert_eq!(render(&table), Err(RenderError::DuplicateColumn));
    table.columns[1].name = "Ä";
    table.columns[2].name = "ä";
    let ddl = render(&table).unwrap();
    let conn = Connection::open_in_memory().unwrap();
    conn.execute(&ddl, []).unwrap();
}

#[test]
fn rejects_lowercase_reserved_table_prefix_before_execution() {
    let mut table = fixture();
    table.name = "sqlite_work";
    let result = render(&table);
    assert_eq!(result, Err(RenderError::ReservedTableName));
}

#[test]
fn rejects_mixed_case_reserved_table_prefix_before_execution() {
    let mut table = fixture();
    table.name = "SqLiTe_work";
    let result = render(&table);
    assert_eq!(result, Err(RenderError::ReservedTableName));
}

#[test]
fn accepts_and_executes_nearby_nonreserved_table_name() {
    let mut table = fixture();
    table.name = "sqliteX_work";
    let ddl = render(&table).expect("nonreserved table name must render");
    let conn = Connection::open_in_memory().unwrap();
    conn.execute(&ddl, []).unwrap();
    let count: i64 = conn.query_row(
        "SELECT count(*) FROM main.sqlite_schema WHERE type = 'table' AND name = ?1",
        ["sqliteX_work"], |row| row.get(0)
    ).unwrap();
    assert_eq!(count, 1);
}

#[derive(rquery_orm::Entity, Debug, PartialEq)]
#[table(name = "PrototypeRoundTrip", sqlite)]
struct PrototypeRoundTrip {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}

#[tokio::test]
async fn generated_ddl_round_trips_through_public_rquery_after_reopen() -> anyhow::Result<()> {
    use rquery_orm::{connect_sqlite, Crud, DatabaseRef, GenericRepository, QueryExecutor};

    let file = TestFile::new();
    let ddl = render(&CreateTable {
        name: "PrototypeRoundTrip",
        columns: vec![
            Column { name: "Id", kind: ColumnType::Integer, nullable: false },
            Column { name: "Name", kind: ColumnType::Text, nullable: false },
            Column { name: "Note", kind: ColumnType::Text, nullable: true },
        ],
    }).map_err(|err| anyhow::anyhow!("prototype renderer rejected the fixture: {err:?}"))?;

    let id20 = PrototypeRoundTrip { id: 20, name: "O'Brien".into(), note: None };
    let id10 = PrototypeRoundTrip { id: 10, name: "María".into(), note: Some("café".into()) };
    {
        let db = connect_sqlite(&file.0).await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        let conn = conn.clone();
        conn.execute_batch(&ddl).await?;
        let repo = GenericRepository::<PrototypeRoundTrip>::new(db);
        repo.insert_async(&id20).await?;
        repo.insert_async(&id10).await?;
        drop(repo);
        conn.close().await?;
    }

    anyhow::ensure!(std::fs::metadata(&file.0)?.len() > 0, "database must exist before reopening");
    let db = connect_sqlite(&file.0).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let repo = GenericRepository::<PrototypeRoundTrip>::new(db);
    let rows = repo.Select().OrderBy("PrototypeRoundTrip.Id").to_list_async().await?;
    assert_eq!(rows, vec![id10, id20]);
    drop(repo);
    conn.close().await?;
    eprintln!("SQLite {}; exact persisted rows: {rows:?}", rusqlite::version());
    Ok(())
}

#[tokio::test]
async fn generated_migration_round_trips_through_public_rquery_after_reopen() -> anyhow::Result<()> {
    use rquery_orm::{connect_sqlite, Crud, DatabaseRef, GenericRepository, QueryExecutor};

    let file = TestFile::new();
    let ddl = render(&CreateTable {
        name: "PrototypeRoundTrip",
        columns: vec![
            Column { name: "Id", kind: ColumnType::Integer, nullable: false },
            Column { name: "Name", kind: ColumnType::Text, nullable: false },
            Column { name: "Note", kind: ColumnType::Text, nullable: true },
        ],
    }).map_err(|err| anyhow::anyhow!("prototype renderer rejected the fixture: {err:?}"))?;

    let id20 = PrototypeRoundTrip { id: 20, name: "O'Brien".into(), note: None };
    let id10 = PrototypeRoundTrip { id: 10, name: "María".into(), note: Some("café".into()) };
    {
        let db = connect_sqlite(&file.0).await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        let conn = conn.clone();
        conn.migrate(&[(1, ddl.as_str())]).await?;
        let repo = GenericRepository::<PrototypeRoundTrip>::new(db);
        repo.insert_async(&id20).await?;
        repo.insert_async(&id10).await?;
        drop(repo);
        conn.close().await?;
    }

    anyhow::ensure!(std::fs::metadata(&file.0)?.len() > 0, "database must exist before reopening");
    assert_schema(&file, 1, &[("PrototypeRoundTrip", "CREATE TABLE \"PrototypeRoundTrip\" (\"Id\" INTEGER NOT NULL, \"Name\" TEXT NOT NULL, \"Note\" TEXT)")]);
    let db = connect_sqlite(&file.0).await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    let conn = conn.clone();
    let repo = GenericRepository::<PrototypeRoundTrip>::new(db);
    let rows = repo.Select().OrderBy("PrototypeRoundTrip.Id").to_list_async().await?;
    assert_eq!(rows, vec![id10, id20]);
    drop(repo);
    conn.close().await?;
    eprintln!("SQLite {}; exact persisted rows: {rows:?}", rusqlite::version());
    Ok(())
}


fn assert_schema(file: &TestFile, version: i32, expected: &[(&str, &str)]) {
    let native = Connection::open_with_flags(&file.0, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), version);
    let mut stmt = native.prepare("SELECT type, name, tbl_name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
    let actual = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))
        .unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
    assert_eq!(actual, expected.iter().map(|(name, sql)| ("table".to_owned(), (*name).to_owned(), (*name).to_owned(), (*sql).to_owned())).collect::<Vec<_>>());
}

fn integer_table(name: &str) -> String {
    render(&CreateTable { name, columns: vec![Column { name: "Value", kind: ColumnType::Integer, nullable: false }] }).unwrap()
}

fn assert_integer_rows(file: &TestFile, sql: &str, expected: &[i64]) {
    let native = Connection::open_with_flags(&file.0, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut stmt = native.prepare(sql).unwrap();
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
    assert_eq!(rows, expected);
}

const BASELINE_SCHEMA: (&str, &str) = ("Baseline", "CREATE TABLE \"Baseline\" (\"Value\" INTEGER NOT NULL)");
const NEW_SCHEMA: (&str, &str) = ("NewAfterV1", "CREATE TABLE \"NewAfterV1\" (\"Value\" INTEGER NOT NULL)");

fn assert_baseline(file: &TestFile) {
    assert_schema(file, 1, &[BASELINE_SCHEMA]);
    assert_integer_rows(file, "SELECT Value FROM main.Baseline ORDER BY Value", &[10, 20]);
}

fn assert_complete(file: &TestFile) {
    assert_schema(file, 2, &[BASELINE_SCHEMA, NEW_SCHEMA]);
    assert_integer_rows(file, "SELECT Value FROM main.Baseline ORDER BY Value", &[10, 20]);
    assert_integer_rows(file, "SELECT Value FROM main.NewAfterV1 ORDER BY Value", &[7]);
}

#[tokio::test]
async fn generated_create_rolls_back_after_ordinary_constraint_failure_and_retry() {
    use rquery_orm::{connect_sqlite, DatabaseRef, SqliteMigrationError};
    let file = TestFile::new();
    let first = format!("{} INSERT INTO main.Baseline VALUES (10), (20);", integer_table("Baseline"));
    let second = format!("{} INSERT INTO main.NewAfterV1 VALUES (7); INSERT INTO main.NewAfterV1 VALUES (NULL);", integer_table("NewAfterV1"));
    let sequence = [(1, first.as_str()), (2, second.as_str())];
    for _ in 0..2 {
        let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
        let error = db.migrate(&sequence).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMigrationError>(),
            Some(SqliteMigrationError::Apply { version: 2, code: Some(rusqlite::ErrorCode::ConstraintViolation) })), "{error:?}");
        assert_baseline(&file);
        db.close().await.unwrap();
        assert_baseline(&file);
    }
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    assert_baseline(&file);
    db.close().await.unwrap();
}

#[tokio::test]
async fn generated_create_repeats_and_rejects_older_supported_version_without_changes() {
    use rquery_orm::{connect_sqlite, DatabaseRef, SqliteMigrationError};
    let file = TestFile::new();
    let first = format!("{} INSERT INTO main.Baseline VALUES (10), (20);", integer_table("Baseline"));
    let second = format!("{} INSERT INTO main.NewAfterV1 VALUES (7);", integer_table("NewAfterV1"));
    let sequence = [(1, first.as_str()), (2, second.as_str())];
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    db.migrate(&sequence[..1]).await.unwrap();
    db.close().await.unwrap();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    db.migrate(&sequence[..1]).await.unwrap();
    assert_baseline(&file);
    db.migrate(&sequence).await.unwrap();
    assert_complete(&file);
    db.close().await.unwrap();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    db.migrate(&sequence).await.unwrap();
    assert_complete(&file);
    let error = db.migrate(&sequence[..1]).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMigrationError>(),
        Some(SqliteMigrationError::UnsupportedVersion { found: 2, supported: 1 })), "{error:?}");
    assert_complete(&file);
    db.close().await.unwrap();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    assert_complete(&file);
    db.close().await.unwrap();
}

#[tokio::test]
async fn generated_complex_identifiers_and_data_survive_migration_and_reopen() {
    use rquery_orm::{connect_sqlite, DatabaseRef};
    let file = TestFile::new();
    let ddl = render(&fixture()).unwrap();
    let sql = format!("{ddl} INSERT INTO main.\"select \"\"table\"\"\" VALUES (2, 'O''Brien', NULL), (1, 'alpha', 'literal; --');");
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    db.migrate(&[(1, sql.as_str())]).await.unwrap();
    db.close().await.unwrap();
    let DatabaseRef::Sqlite(db) = connect_sqlite(&file.0).await.unwrap() else { panic!("expected SQLite") };
    assert_schema(&file, 1, &[("select \"table\"", "CREATE TABLE \"select \"\"table\"\"\" (\"order\" INTEGER NOT NULL, \"display name\" TEXT NOT NULL, \"note\"\"text\" TEXT)")]);
    {
        let native = Connection::open_with_flags(&file.0, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut stmt = native.prepare("SELECT \"order\", \"display name\", \"note\"\"text\" FROM main.\"select \"\"table\"\"\" ORDER BY \"order\"").unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows, vec![(1, "alpha".into(), Some("literal; --".into())), (2, "O'Brien".into(), None)]);
    }
    db.close().await.unwrap();
}
