use rquery_orm::{col, condition, val, Entity, JoinType, Query, SqlDialect, SqlParam};

#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "EmployeeId")]
    employee_id: i32,
    #[column(name = "FirstName")]
    first_name: String,
    #[column(name = "CountryId")]
    country_id: String,
    #[column(name = "HireDate")]
    hire_date: chrono::NaiveDateTime,
}

// RQ-AC-002
#[test]
fn sqlite_select_chain_builds_sql() -> anyhow::Result<()> {
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Join(
            JoinType::Left,
            "Countries C",
            col!("Employees.CountryId").eq(col!("C.CountryId")),
        )
        .Where(condition!(Employee::country_id == "Mex"))
        .OrderBy("Employees.HireDate DESC")
        .Top(5)
        .try_to_sql()?;
    assert_eq!(sql, concat!(
        "SELECT * FROM Employees LEFT JOIN Countries C ",
        "ON (Employees.CountryId = C.CountryId) ",
        "WHERE (Employees.CountryId = ?1) ",
        "ORDER BY Employees.HireDate DESC LIMIT 5"
    ));
    assert_eq!(params, vec![SqlParam::Text("Mex".into())]);
    Ok(())
}

#[test]
fn sqlite_parameterizes_untrusted_values() -> anyhow::Result<()> {
    let payload = "O'Connor'; DROP TABLE Employees; --";
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Where(condition!(Employee::first_name == payload))
        .try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees WHERE (Employees.FirstName = ?1)");
    assert!(!sql.contains(payload));
    assert_eq!(params, vec![SqlParam::Text(payload.into())]);
    Ok(())
}

#[test]
fn sqlite_preserves_parameter_order() -> anyhow::Result<()> {
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Where(col!("Employees.EmployeeId").gt(val!(10))
            .and(col!("Employees.CountryId").eq(val!("Mex"))))
        .try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees WHERE (Employees.EmployeeId > ?1) AND (Employees.CountryId = ?2)");
    assert_eq!(params, vec![SqlParam::I32(10), SqlParam::Text("Mex".into())]);
    Ok(())
}

#[test]
fn sqlite_rejects_negative_limit() {
    assert!(Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Top(-1).try_to_sql().is_err());
}

#[test]
fn sqlite_accepts_zero_limit() -> anyhow::Result<()> {
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Top(0).try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees LIMIT 0");
    assert!(params.is_empty());
    Ok(())
}

#[test]
fn sqlite_rejects_unsupported_join() {
    let result = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Join(JoinType::Full, "Countries C", col!("Employees.CountryId").eq(col!("C.CountryId")))
        .try_to_sql();
    assert!(matches!(
        result.unwrap_err().downcast_ref::<rquery_orm::QueryBuildError>(),
        Some(rquery_orm::QueryBuildError::UnsupportedJoin)
    ));
}

#[test]
fn sqlite_like_and_in_preserve_binding_order() -> anyhow::Result<()> {
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Where(col!("Employees.FirstName").like(val!("A%")))
        .Where(col!("Employees.EmployeeId").in_list(vec![val!(1), val!(2)]))
        .try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees WHERE (Employees.FirstName LIKE ?1) AND Employees.EmployeeId IN (?2, ?3)");
    assert_eq!(params, vec![SqlParam::Text("A%".into()), SqlParam::I32(1), SqlParam::I32(2)]);
    Ok(())
}

#[test]
fn explicit_dialects_preserve_legacy_sql() -> anyhow::Result<()> {
    use rquery_orm::PlaceholderStyle;
    for (dialect, style) in [
        (SqlDialect::Mssql, PlaceholderStyle::AtP),
        (SqlDialect::Postgres, PlaceholderStyle::Dollar),
    ] {
        let legacy = Query::<Employee>::new("Employees", style)
            .Where(condition!(Employee::country_id == "Mex")).Top(5).to_sql();
        let explicit = Query::<Employee>::with_dialect("Employees", dialect)
            .Where(condition!(Employee::country_id == "Mex")).Top(5).try_to_sql()?;
        assert_eq!(legacy, explicit);
    }
    Ok(())
}

#[test]
fn sqlite_parameters_span_join_and_where() -> anyhow::Result<()> {
    let (sql, params) = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Join(JoinType::Inner, "Countries C",
            col!("Employees.CountryId").eq(col!("C.CountryId"))
                .and(col!("C.Name").eq(val!("Mexico"))))
        .Where(condition!(Employee::country_id == "Mex")).try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees INNER JOIN Countries C ON (Employees.CountryId = C.CountryId) AND (C.Name = ?1) WHERE (Employees.CountryId = ?2)");
    assert_eq!(params, vec![SqlParam::Text("Mexico".into()), SqlParam::Text("Mex".into())]);
    Ok(())
}

#[tokio::test]
async fn sqlite_execution_reports_unsupported_without_database() {
    let error = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .to_list_async()
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "SQLite query execution is not implemented yet");
}
