use chrono::NaiveDateTime;
use rquery_orm::{SqliteMappingError, SqliteRow};
use rusqlite::{params, Connection};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

#[test]
fn sqlite_maps_portable_values_without_precision_loss() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("CREATE TABLE Probe (Small INTEGER, Large INTEGER, Flag INTEGER, Name TEXT, Guid TEXT, Amount TEXT, Stamp TEXT, Data BLOB, Optional TEXT);")?;
    let guid = Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    let amount = Decimal::from_str("12345678901234567890.12345678")?;
    let stamp = NaiveDateTime::parse_from_str("2025-01-02 03:04:05.123456789", "%Y-%m-%d %H:%M:%S%.f")?;
    let data = vec![0_u8, 255, 42];
    conn.execute("INSERT INTO Probe VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL)",
        params![i32::MIN, i64::MAX, 1, "O'Connor", guid.to_string(), amount.to_string(), stamp.to_string(), &data])?;
    let mut stmt = conn.prepare("SELECT * FROM Probe")?;
    let mut rows = stmt.query([])?;
    let raw = rows.next()?.expect("seed row");
    let row = SqliteRow::new(raw);
    assert_eq!(row.get::<i32>("Small")?, i32::MIN);
    assert_eq!(row.get::<i64>("Large")?, i64::MAX);
    assert!(row.get::<bool>("Flag")?);
    assert_eq!(row.get::<String>("Name")?, "O'Connor");
    assert_eq!(row.get::<Uuid>("Guid")?, guid);
    assert_eq!(row.get::<Decimal>("Amount")?, amount);
    assert_eq!(row.get::<NaiveDateTime>("Stamp")?, stamp);
    assert_eq!(row.get::<Vec<u8>>("Data")?, data);
    assert_eq!(row.get::<Option<String>>("Optional")?, None);
    assert_eq!(row.get::<Option<String>>("Name")?, Some("O'Connor".into()));
    Ok(())
}

#[test]
fn sqlite_maps_aliases_and_prefixed_columns() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 7 AS t_Id, 9 AS u_Id, 'Ada' AS DisplayName, NULL AS u_Name, 0 AS Disabled")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert_eq!(row.get_prefixed::<i32>("t_", "Id")?, 7);
    assert_eq!(row.get_prefixed::<i32>("u_", "Id")?, 9);
    assert_eq!(row.get::<String>("DisplayName")?, "Ada");
    assert_eq!(row.get_prefixed::<Option<String>>("u_", "Name")?, None);
    assert!(!row.get::<bool>("Disabled")?);
    Ok(())
}

#[test]
fn sqlite_distinguishes_missing_null_and_wrong_storage_class() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT NULL AS Empty, '42' AS TextNumber, 42 AS Number, 1.25 AS RealNumber")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert!(matches!(row.get::<Option<i32>>("Missing"), Err(SqliteMappingError::MissingColumn { .. })));
    assert!(matches!(row.get::<i32>("Empty"), Err(SqliteMappingError::UnexpectedNull { .. })));
    assert!(matches!(row.get::<i32>("TextNumber"), Err(SqliteMappingError::TypeMismatch { .. })));
    assert!(matches!(row.get::<String>("Number"), Err(SqliteMappingError::TypeMismatch { .. })));
    assert!(matches!(row.get::<Decimal>("RealNumber"), Err(SqliteMappingError::TypeMismatch { .. })));
    assert!(matches!(row.get::<Option<i32>>("TextNumber"), Err(SqliteMappingError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn sqlite_rejects_invalid_values_and_redacts_payload() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    let mut stmt = conn.prepare("SELECT 2147483648 AS TooLarge, 2 AS Flag, 'private-guid-value' AS Guid, 'private-decimal-value' AS Amount, 'private-date-value' AS Stamp")?;
    let mut rows = stmt.query([])?;
    let row = SqliteRow::new(rows.next()?.expect("row"));
    assert!(matches!(row.get::<i32>("TooLarge"), Err(SqliteMappingError::InvalidValue { .. })));
    assert!(matches!(row.get::<bool>("Flag"), Err(SqliteMappingError::InvalidValue { .. })));
    let errors = [
        row.get::<Uuid>("Guid").unwrap_err(),
        row.get::<Decimal>("Amount").unwrap_err(),
        row.get::<NaiveDateTime>("Stamp").unwrap_err(),
    ];
    for error in errors {
        assert!(matches!(error, SqliteMappingError::InvalidValue { .. }));
        assert!(!format!("{error} {error:?}").contains("private-"));
    }
    Ok(())
}

#[test]
fn sqlite_left_join_preserves_null_on_optional_side() -> anyhow::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("CREATE TABLE Parent (Id INTEGER); CREATE TABLE Child (Id INTEGER, ParentId INTEGER); INSERT INTO Parent VALUES (1), (2); INSERT INTO Child VALUES (9, 1);")?;
    let mut stmt = conn.prepare("SELECT p.Id AS p_Id, c.Id AS c_Id FROM Parent p LEFT JOIN Child c ON c.ParentId = p.Id ORDER BY p.Id")?;
    let mut rows = stmt.query([])?;
    let first = SqliteRow::new(rows.next()?.expect("first"));
    assert_eq!(first.get_prefixed::<Option<i32>>("c_", "Id")?, Some(9));
    let second = SqliteRow::new(rows.next()?.expect("second"));
    assert_eq!(second.get_prefixed::<i32>("p_", "Id")?, 2);
    assert_eq!(second.get_prefixed::<Option<i32>>("c_", "Id")?, None);
    assert!(matches!(second.get_prefixed::<i32>("c_", "Id"), Err(SqliteMappingError::UnexpectedNull { .. })));
    Ok(())
}
