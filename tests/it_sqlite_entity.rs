use rquery_orm::{Entity, FromSqliteRow, SqliteMappingError, SqliteRow};
use rusqlite::Connection;

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Employees", sqlite)]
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
#[table(name = "Countries", sqlite)]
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


// f64 is supported by both legacy row drivers, but is deliberately not
// part of the portable SQLite scalar contract. Exclude it from legacy DML.
#[derive(Entity, Debug)]
#[table(name = "Legacy")]
struct Legacy {
    #[key(name = "Id")]
    id: i32,
    #[column(ignore_in_insert, ignore_in_update)]
    ratio: f64,
}

#[test]
fn legacy_entity_does_not_require_sqlite_scalar_support() {
    use rquery_orm::{FromRowNamed, FromRowWithPrefix, Persistable, PlaceholderStyle};
    fn legacy<T: FromRowNamed + FromRowWithPrefix + Persistable>() {}
    legacy::<Legacy>();
    let item = Legacy { id: 3, ratio: 1.25 };
    assert_eq!(item.ratio, 1.25);
    let (sql, params, _) = item.build_insert(PlaceholderStyle::Dollar);
    assert_eq!(sql, "INSERT INTO Legacy (Id) VALUES ($1)");
    assert_eq!(params.len(), 1);
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "WithExtras", sqlite)]
struct WithExtras {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
    #[column(ignore)]
    transient: String,
    #[relation(foreign_key = "Id", table = "Countries")]
    country: Option<Country>,
}

#[test]
fn derived_entity_defaults_ignored_and_relation_fields() -> anyhow::Result<()> {
    use rquery_orm::{Persistable, PlaceholderStyle};
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 7 AS Id, 'test' AS Label, 8 AS t_Id, 'prefix' AS t_Label")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    let entity = WithExtras::from_sqlite_row(&row)?;
    assert_eq!(entity, WithExtras { id: 7, label: "test".into(), transient: String::new(), country: None });
    assert_eq!(WithExtras::from_sqlite_row_with_prefix(&row, "t")?, WithExtras { id: 8, label: "prefix".into(), transient: String::new(), country: None });
    let (sql, params, _) = entity.build_insert(PlaceholderStyle::AtP);
    assert_eq!(sql, "INSERT INTO WithExtras (Id, Label) VALUES (@P1, @P2)");
    assert_eq!(params.len(), 2);
    assert_eq!(WithExtras::table().relations.len(), 1);
    assert_eq!(WithExtras::table().relations[0].foreign_key, "Id");
    assert!(WithExtras::table().columns.iter().any(|c| c.name == "transient" && c.ignore));
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Composite", sqlite)]
struct Composite {
    #[key(name = "A")]
    a: i32,
    #[key(name = "B")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Keyless", sqlite)]
struct Keyless {
    #[column(name = "Label")]
    label: String,
}

#[test]
fn derived_optional_composite_entity_requires_complete_key() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 1 AS u_A, 2 AS u_B, 'present' AS u_Label UNION ALL SELECT NULL, NULL, NULL UNION ALL SELECT 1, NULL, 'partial' UNION ALL SELECT NULL, 2, 'partial' UNION ALL SELECT 'bad', 2, 'invalid'")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("present"));
    assert_eq!(Composite::from_optional_sqlite_row_with_prefix(&row, "u")?, Some(Composite { a: 1, b: 2, label: "present".into() }));
    let row = SqliteRow::new(rows.next()?.expect("absent"));
    assert_eq!(Composite::from_optional_sqlite_row_with_prefix(&row, "u")?, None);
    for _ in 0..2 {
        let row = SqliteRow::new(rows.next()?.expect("partial"));
        assert!(matches!(Composite::from_optional_sqlite_row_with_prefix(&row, "u"), Err(SqliteMappingError::PartialEntityKey { .. })));
    }
    let row = SqliteRow::new(rows.next()?.expect("invalid"));
    assert!(matches!(Composite::from_optional_sqlite_row_with_prefix(&row, "u"), Err(SqliteMappingError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn derived_optional_entity_rejects_missing_key_column_and_keyless_metadata() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT NULL AS u_A, 'test' AS u_Label")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert!(matches!(Composite::from_optional_sqlite_row_with_prefix(&row, "u"),
        Err(SqliteMappingError::MissingColumn { ref column }) if column == "u_B"));
    assert!(matches!(Keyless::from_optional_sqlite_row_with_prefix(&row, "u"),
        Err(SqliteMappingError::MissingEntityKey { .. })));
    Ok(())
}
