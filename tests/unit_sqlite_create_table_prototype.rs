use rusqlite::{params, Connection, OpenFlags};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
enum ColumnType {
    Integer,
    Text,
}

struct Column<'a> {
    name: &'a str,
    kind: ColumnType,
    nullable: bool,
}

struct CreateTable<'a> {
    name: &'a str,
    columns: Vec<Column<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
enum RenderError {
    EmptyIdentifier,
    NulIdentifier,
    EmptyColumns,
    DuplicateColumn,
    ReservedTableName,
}

fn validate_identifier(name: &str) -> Result<(), RenderError> {
    if name.is_empty() {
        return Err(RenderError::EmptyIdentifier);
    }
    if name.contains('\0') {
        return Err(RenderError::NulIdentifier);
    }
    Ok(())
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn render(table: &CreateTable<'_>) -> Result<String, RenderError> {
    validate_identifier(table.name)?;
    if table.name.as_bytes().get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"sqlite_")) {
        return Err(RenderError::ReservedTableName);
    }
    if table.columns.is_empty() {
        return Err(RenderError::EmptyColumns);
    }
    for (index, column) in table.columns.iter().enumerate() {
        validate_identifier(column.name)?;
        if table.columns[..index].iter().any(|previous| {
            previous.name.eq_ignore_ascii_case(column.name)
        }) {
            return Err(RenderError::DuplicateColumn);
        }
    }

    let columns = table.columns.iter().map(|column| {
        let kind = match column.kind {
            ColumnType::Integer => "INTEGER",
            ColumnType::Text => "TEXT",
        };
        let nullability = if column.nullable { "" } else { " NOT NULL" };
        format!("{} {}{}", quote_identifier(column.name), kind, nullability)
    }).collect::<Vec<_>>().join(", ");
    Ok(format!("CREATE TABLE main.{} ({});", quote_identifier(table.name), columns))
}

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
    assert!(result.is_err(), "reserved table name must be rejected by renderer: {result:?}");
}

#[test]
fn rejects_mixed_case_reserved_table_prefix_before_execution() {
    let mut table = fixture();
    table.name = "SqLiTe_work";
    let result = render(&table);
    assert!(result.is_err(), "reserved table name must be rejected by renderer: {result:?}");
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
