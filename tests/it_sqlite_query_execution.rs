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


#[tokio::test]
async fn sqlite_single_respects_zero_and_rejects_negative_limit() -> anyhow::Result<()> {
    let repo = GenericRepository::<Employee>::new(fixture().await?);
    assert!(repo.Select().Top(0).to_single_async().await?.is_none());
    let error = repo.Select().Top(-1).to_single_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::QueryBuildError>(),
        Some(rquery_orm::QueryBuildError::NegativeLimit)));
    let row = repo.Select().OrderBy("Employees.EmployeeId DESC")
        .Top(2).to_single_async().await?.expect("row");
    assert_eq!(row.id, 3);
    Ok(())
}

#[tokio::test]
async fn sqlite_select_associates_join_and_where_parameters() -> anyhow::Result<()> {
    let repo = GenericRepository::<Employee>::new(fixture().await?);
    let rows = repo.Select()
        .Join(JoinType::Inner, "Countries C",
            col!("Employees.CountryId").eq(col!("C.CountryId"))
                .and(col!("C.Name").eq(Expr::Param(SqlParam::Text("Mexico".into())))))
        .Where(condition!(Employee::name == "Ana"))
        .to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2]);
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "MappingProbe", sqlite)]
struct MappingProbe {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_owned_mapping_matches_native_for_alias_and_typed_errors() -> anyhow::Result<()> {
    use rquery_orm::{FromSqliteRow, SqliteMappingError, SqliteRow};
    use rusqlite::types::Type;
    fn signature(error: &SqliteMappingError) -> (&'static str, &str, Option<Type>) {
        match error {
            SqliteMappingError::MissingColumn { column } => ("missing", column, None),
            SqliteMappingError::UnexpectedNull { column, .. } => ("null", column, None),
            SqliteMappingError::TypeMismatch { column, actual, .. } => ("type", column, Some(*actual)),
            SqliteMappingError::InvalidValue { column, .. } => ("invalid", column, None),
            other => panic!("unexpected mapping error: {other}"),
        }
    }
    let cases = [
        ("SELECT 7 AS iD, 'ok' AS lAbEl", None),
        ("SELECT 7 AS Id, NULL AS Label", Some(("null", "Label", None))),
        ("SELECT 7 AS Id, 'ok' AS Other", Some(("missing", "Label", None))),
        ("SELECT 7 AS Id, 42 AS Label", Some(("type", "Label", Some(Type::Integer)))),
        ("SELECT 7 AS Id, CAST(X'FF' AS TEXT) AS Label", Some(("invalid", "Label", None))),
    ];
    let native = rusqlite::Connection::open_in_memory()?;
    for (select, expected_error) in cases {
        let mut stmt = native.prepare(select)?;
        let mut rows = stmt.query([])?;
        let native_result = MappingProbe::from_sqlite_row(&SqliteRow::new(rows.next()?.expect("native row")));
        let db = connect_sqlite(":memory:").await?;
        let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
        conn.execute_batch(&format!("CREATE VIEW MappingProbe AS {select}")).await?;
        let repo = GenericRepository::<MappingProbe>::new(db);
        let owned_result = repo.Select().to_single_async().await;
        if let Some(expected) = expected_error {
            let native_error = native_result.unwrap_err();
            let owned_error = owned_result.unwrap_err();
            let typed = owned_error.downcast_ref::<SqliteMappingError>().expect("typed mapping error");
            assert_eq!(signature(&native_error), expected, "{select}");
            assert_eq!(signature(typed), expected, "{select}");
        } else {
            let expected = MappingProbe { id: 7, label: "ok".into() };
            assert_eq!(native_result?, expected);
            assert_eq!(owned_result?, Some(expected));
        }
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_typed_text_equality_requires_canonical_storage() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE Probe (Id INTEGER, Large INTEGER, Flag INTEGER, Name TEXT, Guid TEXT, Amount TEXT, Stamp TEXT, Optional TEXT); INSERT INTO Probe VALUES (1, 1, 1, 'canonical', '12345678-1234-5678-9abc-def012345678', '1.20', '2025-01-02 03:04:05', NULL), (2, 1, 1, 'alternate', '12345678-1234-5678-9ABC-DEF012345678', '1.200', '2025-01-02T03:04:05', NULL);").await?;
    let repo = GenericRepository::<Probe>::new(db);
    let rows = repo.Select().OrderBy("Probe.Id").to_list_async().await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].guid, rows[1].guid);
    assert_eq!(rows[0].stamp, rows[1].stamp);
    let amount = rust_decimal::Decimal::from_str_exact(&rows[0].amount)?;
    assert_eq!(amount, rust_decimal::Decimal::from_str_exact(&rows[1].amount)?);
    for (column, value) in [
        ("Probe.Guid", SqlParam::Uuid(rows[1].guid)),
        ("Probe.Stamp", SqlParam::DateTime(rows[1].stamp)),
        ("Probe.Amount", SqlParam::Decimal(amount)),
    ] {
        let matched = repo.Select().Where(col!(column).eq(Expr::Param(value))).to_list_async().await?;
        assert_eq!(matched.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1], "{column}");
    }
    // Explicit text predicates can still address noncanonical stored values.
    for (column, value) in [
        ("Probe.Guid", "12345678-1234-5678-9ABC-DEF012345678"),
        ("Probe.Stamp", "2025-01-02T03:04:05"),
        ("Probe.Amount", "1.200"),
    ] {
        let matched = repo.Select().Where(col!(column).eq(Expr::Param(SqlParam::Text(value.into())))).to_list_async().await?;
        assert_eq!(matched.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2], "{column}");
    }
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "Linq04OrderRows", sqlite)]
struct Linq04OrderRow {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Bucket")]
    bucket: i32,
    #[column(name = "Rank")]
    rank: i32,
}

#[tokio::test]
async fn sqlite_linq04b_typed_order_returns_expected_rows() -> anyhow::Result<()> {
    use rquery_orm::{order_columns, query::OrderColumns};
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE Linq04OrderRows (Id INT NOT NULL PRIMARY KEY, Bucket INT NOT NULL, Rank INT NOT NULL);\nINSERT INTO Linq04OrderRows (Id, Bucket, Rank) VALUES (40,2,7),(10,1,9),(30,1,9),(20,2,3),(50,1,4);\n").await?;
    let repo = GenericRepository::<Linq04OrderRow>::new(db);
    // Exact returned sequence: no client-side sort or post-seed writes.
    let rows = repo.Select().OrderByAsc(Linq04OrderRow::columns().id)?.to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 20, 30, 40, 50], "single_asc");
    let rows = repo.Select().OrderByDesc(Linq04OrderRow::columns().id)?.to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![50, 40, 30, 20, 10], "single_desc");
    let rows = repo.Select().OrderByAsc(order_columns!(Linq04OrderRow, bucket, id))?.to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 30, 50, 20, 40], "group_asc");
    let rows = repo.Select().OrderByDesc(order_columns!(Linq04OrderRow, bucket, id))?.to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![40, 20, 50, 30, 10], "group_desc");
    let rows = repo.Select().OrderByAsc(Linq04OrderRow::columns().bucket)?
        .ThenByDesc(Linq04OrderRow::columns().rank)?
        .ThenByAsc(Linq04OrderRow::columns().id)?.to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 30, 50, 40, 20], "mixed");
    let rows = repo.Select().Where(condition!(Linq04OrderRow::bucket == 1)).OrderByAsc(Linq04OrderRow::columns().bucket)?
        .ThenByDesc(Linq04OrderRow::columns().rank)?
        .ThenByAsc(Linq04OrderRow::columns().id)?
        .Top(2).to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 30], "filtered_top2");
    let rows = repo.Select().OrderByAsc(Linq04OrderRow::columns().bucket)?
        .ThenByDesc(Linq04OrderRow::columns().rank)?
        .ThenByAsc(Linq04OrderRow::columns().id)?
        .Top(4).to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 30, 50, 40], "mixed_top4");
    let rows = repo.Select().OrderByAsc(Linq04OrderRow::columns().id)?
        .Top(0).to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), Vec::<i32>::new(), "top_zero");
    let rows = repo.Select().OrderByDesc(Linq04OrderRow::columns().id)?
        .OrderBy("Linq04OrderRows.Bucket ASC, Linq04OrderRows.Rank DESC, Linq04OrderRows.Id ASC").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![10, 30, 50, 40, 20], "raw_replaces_typed");
    Ok(())
}
