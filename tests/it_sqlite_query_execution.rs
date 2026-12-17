use chrono::NaiveDateTime;
use rquery_orm::{
    col, condition, connect_sqlite, DatabaseRef, Entity, Expr, GenericRepository,
    JoinType, QueryExecutor, SqlParam,
};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Employees", sqlite)]
struct Employee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    name: String,
    #[column(name = "CountryId")]
    country: String,
    #[column(name = "HireDate")]
    hire_date: NaiveDateTime,
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else {
        anyhow::bail!("expected SQLite");
    };
    conn.execute_batch(include_str!("sqlite_setup.sql")).await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_select_join_filter_order_limit() -> anyhow::Result<()> {
    let repo = GenericRepository::<Employee>::new(fixture().await?);
    let rows = repo.Select()
        .Join(JoinType::Left, "Countries C", col!("Employees.CountryId").eq(col!("C.CountryId")))
        .Where(condition!(Employee::country == "Mex"))
        .OrderBy("Employees.HireDate DESC").Top(1)
        .to_list_async().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, 2);
    assert_eq!(rows[0].name, "Ana");
    assert_eq!(rows[0].country, "Mex");
    assert_eq!(rows[0].hire_date.to_string(), "2024-01-01 00:00:00");
    Ok(())
}

#[tokio::test]
async fn sqlite_select_binds_sql_looking_text_without_side_effects() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Trusted constant fixture only; the query below must bind the value.
    conn.execute_batch("INSERT INTO Employees VALUES (10, 'O''Connor''; DROP TABLE Employees; --', 'USA', '2022-01-01 00:00:00');").await?;
    let repo = GenericRepository::<Employee>::new(db);
    let payload = "O'Connor'; DROP TABLE Employees; --";
    let rows = repo.Select().Where(condition!(Employee::name == payload)).to_list_async().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, payload);
    assert_eq!(rows[0].id, 10);
    assert_eq!(repo.Select().to_list_async().await?.len(), 4);
    Ok(())
}

#[tokio::test]
async fn sqlite_select_preserves_parameter_order_for_like_in_and_filters() -> anyhow::Result<()> {
    let repo = GenericRepository::<Employee>::new(fixture().await?);
    let rows = repo.Select()
        .Where(col!("Employees.FirstName").like(Expr::Param(SqlParam::Text("A%".into())))
            .and(col!("Employees.EmployeeId").in_list(vec![Expr::Param(SqlParam::I32(3)), Expr::Param(SqlParam::I32(2))]))
            .and(condition!(Employee::country == "Mex")))
        .to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2]);
    Ok(())
}

#[tokio::test]
async fn sqlite_select_returns_empty_and_single_results() -> anyhow::Result<()> {
    let repo = GenericRepository::<Employee>::new(fixture().await?);
    assert!(repo.Select().Where(condition!(Employee::id == 999)).to_list_async().await?.is_empty());
    assert!(repo.Select().Where(condition!(Employee::id == 999)).to_single_async().await?.is_none());
    let row = repo.Select().OrderBy("Employees.EmployeeId DESC").to_single_async().await?.expect("row");
    assert_eq!(row.id, 3);
    assert!(repo.Select().Top(0).to_list_async().await?.is_empty());
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Probe", sqlite)]
struct Probe {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Large")]
    large: i64,
    #[column(name = "Flag")]
    flag: bool,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Guid", ignore_in_insert, ignore_in_update)]
    guid: uuid::Uuid,
    #[column(name = "Amount", ignore_in_insert, ignore_in_update)]
    amount: String,
    #[column(name = "Stamp")]
    stamp: NaiveDateTime,
    // Data remains a BLOB in the SQL fixture and is tested through the
    // bound predicate, not through the legacy Entity row decoder.
    #[column(name = "Optional", allow_null)]
    optional: Option<String>,
}

#[tokio::test]
async fn sqlite_select_binds_all_portable_parameter_variants() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE Probe (Id INTEGER, Large INTEGER, Flag INTEGER, Name TEXT, Guid TEXT, Amount TEXT, Stamp TEXT, Data BLOB, Optional TEXT); INSERT INTO Probe VALUES (7, 9223372036854775807, 1, 'Ada', '12345678-1234-5678-9abc-def012345678', '12345678901234567890.12345678', '2025-01-02 03:04:05.123456789', X'00FF2A', NULL);").await?;
    let guid = uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?;
    let amount = rust_decimal::Decimal::from_str_exact("12345678901234567890.12345678")?;
    let stamp = NaiveDateTime::parse_from_str("2025-01-02 03:04:05.123456789", "%Y-%m-%d %H:%M:%S%.f")?;
    let repo = GenericRepository::<Probe>::new(db);
    let mut predicate = col!("Probe.Id").eq(Expr::Param(SqlParam::I32(7)));
    for (column, value) in [
        ("Probe.Large", SqlParam::I64(i64::MAX)),
        ("Probe.Flag", SqlParam::Bool(true)),
        ("Probe.Name", SqlParam::Text("Ada".into())),
        ("Probe.Guid", SqlParam::Uuid(guid)),
        ("Probe.Amount", SqlParam::Decimal(amount)),
        ("Probe.Stamp", SqlParam::DateTime(stamp)),
        ("Probe.Data", SqlParam::Bytes(vec![0, 255, 42])),
    ] {
        predicate = predicate.and(col!(column).eq(Expr::Param(value)));
    }
    // COALESCE is a trusted SQL expression, with the NULL value bound as a parameter.
    predicate = predicate.and(col!("COALESCE(Probe.Optional, '')").eq(Expr::Param(SqlParam::Text(String::new()))))
        .and(Expr::Binary {
            left: Box::new(Expr::Param(SqlParam::Null)),
            op: "IS",
            right: Box::new(col!("NULL")),
        });
    let rows = repo.Select().Where(predicate).to_list_async().await?;
    assert_eq!(rows, vec![Probe { id: 7, large: i64::MAX, flag: true, name: "Ada".into(), guid, amount: amount.to_string(), stamp, optional: None }]);
    assert!(repo.Select().Where(col!("Probe.Data").eq(Expr::Param(SqlParam::Bytes(vec![0, 255, 43])))).to_list_async().await?.is_empty());
    // SQL NULL equality is UNKNOWN, not true.
    assert!(repo.Select().Where(col!("Probe.Optional").eq(Expr::Param(SqlParam::Null))).to_list_async().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite_select_preserves_connection_isolation() -> anyhow::Result<()> {
    let first = fixture().await?;
    let second = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &first else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO Employees VALUES (10, 'Isolated', 'USA', '2022-01-01 00:00:00');").await?;
    let first = GenericRepository::<Employee>::new(first);
    let second = GenericRepository::<Employee>::new(second);
    assert_eq!(first.Select().Where(condition!(Employee::id == 10)).to_list_async().await?.len(), 1);
    assert!(second.Select().Where(condition!(Employee::id == 10)).to_list_async().await?.is_empty());
    Ok(())
}
