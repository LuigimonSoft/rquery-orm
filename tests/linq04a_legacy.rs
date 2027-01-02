use rquery_orm::{Entity, Query, SqlDialect, SqlParam, condition};

#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "EmployeeId")] employee_id: i32,
    #[column(name = "CountryId")] country: String,
    #[column(name = "HireDate")] hire_date: chrono::NaiveDateTime,
}

#[test]
fn legacy_raw_and_constants() -> anyhow::Result<()> {
    let _: &'static str = Employee::hire_date;
    assert_eq!(Employee::hire_date, "HireDate");
    let q = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite)
        .Where(condition!(Employee::country == "Mex")).OrderBy("Employees.HireDate DESC").Top(5);
    assert_eq!(q.try_to_sql()?, ("SELECT * FROM Employees WHERE (Employees.CountryId = ?1) ORDER BY Employees.HireDate DESC LIMIT 5".to_string(), vec![SqlParam::Text("Mex".into())]));
    Ok(())
}

#[test]
fn legacy_no_order_and_raw_replacement() -> anyhow::Result<()> {
    let q = Query::<Employee>::with_dialect("Employees", SqlDialect::Postgres);
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees");
    let q = q.OrderBy("Employees.HireDate DESC").OrderBy("Employees.EmployeeId");
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.EmployeeId");
    Ok(())
}
