use rquery_orm::{Entity, FromSqliteRow, SqliteMappingError, SqliteRow};
use rusqlite::Connection;

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    name: String,
    #[column(name = "Active")]
    active: bool,
    #[column(name = "Email", allow_null)]
    email: Option<String>,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Countries")]
struct Country {
    #[key(name = "CountryId")]
    id: i32,
    #[column(name = "CountryName")]
    name: String,
}

#[test]
fn derived_entity_reads_named_columns() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 'Ana' AS FirstName, NULL AS Email, 7 AS EmployeeId, 1 AS Active")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert_eq!(Employee::from_sqlite_row(&row)?, Employee {
        id: 7, name: "Ana".into(), active: true, email: None,
    });
    assert_eq!(Employee::table().name, "Employees");
    Ok(())
}

#[test]
fn derived_entities_read_prefixed_columns() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 7 AS t_EmployeeId, 'Ana' AS t_FirstName, 0 AS t_Active, 'ana@example.test' AS t_Email, 9 AS u_CountryId, 'Canada' AS u_CountryName")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert_eq!(Employee::from_sqlite_row_with_prefix(&row, "t")?, Employee {
        id: 7, name: "Ana".into(), active: false, email: Some("ana@example.test".into()),
    });
    assert_eq!(Country::from_sqlite_row_with_prefix(&row, "u")?, Country { id: 9, name: "Canada".into() });
    Ok(())
}

#[test]
fn derived_entity_reports_typed_mapping_errors() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 7 AS EmployeeId, NULL AS FirstName, 1 AS Active, NULL AS Email")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert!(matches!(Employee::from_sqlite_row(&row),
        Err(SqliteMappingError::UnexpectedNull { ref column, .. }) if column == "FirstName"));
    Ok(())
}

#[test]
fn derived_optional_entity_distinguishes_absent_join_from_invalid_row() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("CREATE TABLE Employee (Id INTEGER, CountryId INTEGER); CREATE TABLE Country (Id INTEGER, Name TEXT); INSERT INTO Employee VALUES (1, 9), (2, NULL), (3, 10); INSERT INTO Country VALUES (9, 'Canada'), (10, NULL);")?;
    let mut stmt = conn.prepare("SELECT c.Id AS u_CountryId, c.Name AS u_CountryName FROM Employee e LEFT JOIN Country c ON c.Id = e.CountryId ORDER BY e.Id")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("matched"));
    assert_eq!(Country::from_optional_sqlite_row_with_prefix(&row, "u")?, Some(Country { id: 9, name: "Canada".into() }));
    let row = SqliteRow::new(rows.next()?.expect("absent"));
    assert_eq!(Country::from_optional_sqlite_row_with_prefix(&row, "u")?, None);
    let row = SqliteRow::new(rows.next()?.expect("malformed"));
    assert!(matches!(Country::from_optional_sqlite_row_with_prefix(&row, "u"),
        Err(SqliteMappingError::UnexpectedNull { .. })));
    Ok(())
}
