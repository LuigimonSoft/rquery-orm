use rquery_orm::{Entity, Query, SqlDialect, SqlParam, condition, col, val, order_columns};
use rquery_orm::query::{OrderColumn, OrderColumns, TypedOrderError};

#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "EmployeeId")]
    employee_id: i32,
    #[column(name = "HireDate")]
    hire_date: chrono::NaiveDateTime,
    #[column(name = "FirstName")]
    first_name: String,
    #[column(name = "CountryId")]
    country: String,
}

fn query(dialect: SqlDialect) -> Query<Employee> {
    Query::<Employee>::with_dialect("Employees", dialect)
}

#[test]
fn b01_single_accessor_asc() -> anyhow::Result<()> {
    let _: &'static str = Employee::hire_date;
    assert_eq!(Employee::hire_date, "HireDate");
    let (sql, params) = query(SqlDialect::Sqlite)
        .OrderByAsc(Employee::columns().hire_date)?.try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees ORDER BY Employees.HireDate ASC");
    assert!(params.is_empty());
    Ok(())
}

#[test]
fn b02_single_macro_desc_then_accessor() -> anyhow::Result<()> {
    let group: [OrderColumn<Employee>; 1] = order_columns!(Employee, hire_date,);
    let (sql, params) = query(SqlDialect::Postgres)
        .OrderByDesc(group)?.ThenByAsc(Employee::columns().employee_id)?.try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees ORDER BY Employees.HireDate DESC, Employees.EmployeeId ASC");
    assert!(params.is_empty());
    Ok(())
}

#[test]
fn b03_group_order_and_mixed_directions() -> anyhow::Result<()> {
    let (sql, params) = query(SqlDialect::Mssql)
        .OrderByAsc(order_columns!(Employee, country, first_name))?
        .ThenByDesc(order_columns!(Employee, hire_date, employee_id,))?.try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees ORDER BY Employees.CountryId ASC, Employees.FirstName ASC, Employees.HireDate DESC, Employees.EmployeeId DESC");
    assert!(params.is_empty());
    Ok(())
}

#[test]
fn b04_primary_and_legacy_replace() -> anyhow::Result<()> {
    let q = query(SqlDialect::Sqlite).OrderBy("Employees.CountryId DESC")
        .OrderByAsc(Employee::columns().hire_date)?
        .ThenByDesc(Employee::columns().first_name)?;
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.HireDate ASC, Employees.FirstName DESC");
    let q = q.OrderByDesc(Employee::columns().employee_id)?;
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.EmployeeId DESC");
    let q = q.OrderBy("Employees.CountryId ASC");
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.CountryId ASC");
    assert!(matches!(q.ThenByAsc(Employee::columns().hire_date), Err(TypedOrderError::MissingTypedOrder)));
    Ok(())
}

#[test]
fn b05_append_requires_typed_primary() {
    assert!(matches!(query(SqlDialect::Postgres).ThenByAsc(Employee::columns().employee_id), Err(TypedOrderError::MissingTypedOrder)));
    assert!(matches!(query(SqlDialect::Postgres).OrderBy("Employees.EmployeeId").ThenByDesc(Employee::columns().hire_date), Err(TypedOrderError::MissingTypedOrder)));
}

#[test]
fn b06_empty_groups_precede_missing_primary() -> anyhow::Result<()> {
    let empty: [OrderColumn<Employee>; 0] = [];
    assert!(matches!(query(SqlDialect::Sqlite).OrderByAsc(empty), Err(TypedOrderError::EmptyOrderGroup)));
    let empty: [OrderColumn<Employee>; 0] = [];
    assert!(matches!(query(SqlDialect::Sqlite).ThenByDesc(empty), Err(TypedOrderError::EmptyOrderGroup)));
    let empty: [OrderColumn<Employee>; 0] = [];
    assert!(matches!(query(SqlDialect::Sqlite).OrderBy("Employees.EmployeeId").ThenByAsc(empty), Err(TypedOrderError::EmptyOrderGroup)));
    let empty: [OrderColumn<Employee>; 0] = [];
    assert!(matches!(query(SqlDialect::Sqlite).OrderByDesc(Employee::columns().employee_id)?.ThenByAsc(empty), Err(TypedOrderError::EmptyOrderGroup)));
    Ok(())
}

#[test]
fn b07_duplicate_and_casefold_ambiguous_columns() -> anyhow::Result<()> {
    assert!(matches!(query(SqlDialect::Sqlite).OrderByAsc(order_columns!(Employee, employee_id, employee_id)), Err(TypedOrderError::DuplicateColumn)));
    assert!(matches!(query(SqlDialect::Sqlite).OrderByAsc(Employee::columns().employee_id)?.ThenByDesc(order_columns!(Employee, hire_date, employee_id)), Err(TypedOrderError::DuplicateColumn)));
    #[derive(Entity, Debug)]
    #[table(name = "Ambiguous")]
    struct Ambiguous {
        #[key(name = "Id")] id: i32,
        #[column(name = "Code")] first: String,
        #[column(name = "code")] second: String,
    }
    assert!(matches!(Query::<Ambiguous>::with_dialect("Ambiguous", SqlDialect::Sqlite).OrderByAsc(Ambiguous::columns().first), Err(TypedOrderError::AmbiguousColumn)));
    Ok(())
}

#[test]
fn b08_table_and_identifier_validation() {
    assert!(matches!(Query::<Employee>::with_dialect("employees", SqlDialect::Sqlite).OrderByAsc(Employee::columns().hire_date), Err(TypedOrderError::TableMismatch)));
    assert!(matches!(Query::<Employee>::with_dialect("Employees E", SqlDialect::Sqlite).OrderByAsc(Employee::columns().hire_date), Err(TypedOrderError::TableMismatch)));
    #[derive(Entity, Debug)]
    #[table(name = "Example")]
    struct BadColumn {
        #[key(name = "Id")] id: i32,
        #[column(name = "Display Name")] display: String,
    }
    assert!(matches!(Query::<BadColumn>::with_dialect("Example", SqlDialect::Sqlite).OrderByAsc(BadColumn::columns().display), Err(TypedOrderError::UnsupportedIdentifier)));
}

#[test]
fn b09_ignored_and_unknown_metadata() {
    #[derive(Entity, Debug)]
    #[table(name = "Example")]
    struct Example {
        #[key(name = "Id")] id: i32,
        #[column(name = "Notes", ignore)] notes: String,
    }
    assert!(matches!(Query::<Example>::with_dialect("Example", SqlDialect::Sqlite).OrderByAsc(Example::columns().notes), Err(TypedOrderError::IgnoredColumn)));
    // The derive's doc-hidden bridge is not authority; the typed setter must
    // still validate an otherwise well-formed name against exact metadata.
    let unknown = OrderColumn::<Example>::__from_mapped_name("Missing");
    assert!(matches!(Query::<Example>::with_dialect("Example", SqlDialect::Sqlite).OrderByAsc(unknown), Err(TypedOrderError::UnknownColumn)));
}

#[test]
fn b10_exact_dialect_top_and_params() -> anyhow::Result<()> {
    let cases = [
        (SqlDialect::Mssql, "SELECT TOP(3) * FROM Employees WHERE (Employees.CountryId = @P1) AND (Employees.EmployeeId > @P2) ORDER BY Employees.HireDate DESC, Employees.EmployeeId ASC"),
        (SqlDialect::Postgres, "SELECT * FROM Employees WHERE (Employees.CountryId = $1) AND (Employees.EmployeeId > $2) ORDER BY Employees.HireDate DESC, Employees.EmployeeId ASC LIMIT 3"),
        (SqlDialect::Sqlite, "SELECT * FROM Employees WHERE (Employees.CountryId = ?1) AND (Employees.EmployeeId > ?2) ORDER BY Employees.HireDate DESC, Employees.EmployeeId ASC LIMIT 3"),
    ];
    for (dialect, expected) in cases {
        let q = query(dialect).Where(condition!(Employee::country == "Mex"))
            .Where(col!("Employees.EmployeeId").gt(val!(10)))
            .OrderByDesc(Employee::columns().hire_date)?
            .ThenByAsc(Employee::columns().employee_id)?.Top(3);
        let (sql, params) = q.try_to_sql()?;
        assert_eq!(sql, expected);
        assert_eq!(params, vec![SqlParam::Text("Mex".into()), SqlParam::I32(10)]);
        assert_eq!(q.to_sql(), (sql, params));
    }
    let q = query(SqlDialect::Sqlite).OrderByAsc(Employee::columns().employee_id)?.Top(0);
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.EmployeeId ASC LIMIT 0");
    let q = query(SqlDialect::Sqlite).OrderByAsc(Employee::columns().employee_id)?.Top(-1);
    assert!(q.try_to_sql().is_err());
    Ok(())
}

#[test]
fn b11_legacy_and_no_order_unchanged() -> anyhow::Result<()> {
    let (sql, params) = query(SqlDialect::Sqlite).try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM Employees");
    assert!(params.is_empty());
    let q = query(SqlDialect::Postgres).OrderBy("Employees.HireDate DESC");
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.HireDate DESC");
    let q = q.OrderByAsc(Employee::columns().hire_date)?;
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Employees ORDER BY Employees.HireDate ASC");
    assert_eq!(q.OrderBy("Employees.HireDate DESC, Employees.EmployeeId").try_to_sql()?.0,
        "SELECT * FROM Employees ORDER BY Employees.HireDate DESC, Employees.EmployeeId");
    Ok(())
}

mod visibility {
    use super::*;
    pub mod nested {
        use super::*;
        #[derive(Entity, Debug)]
        #[table(name = "Visible")]
        pub struct Public {
            #[key(name = "Id")] pub id: i32,
            #[column(name = "CrateValue")] pub(crate) crate_value: i32,
            #[column(name = "ParentValue")] pub(super) parent_value: String,
            #[column(name = "ScopedValue")] pub(in crate::visibility) scoped_value: bool,
            #[column(name = "PrivateValue")] private_value: i64,
        }
        pub fn private_order() -> anyhow::Result<String> {
            Ok(Query::<Public>::with_dialect("Visible", SqlDialect::Sqlite)
                .OrderByAsc(Public::columns().private_value)?.try_to_sql()?.0)
        }
    }
    pub fn restricted_orders() -> anyhow::Result<String> {
        let group = [nested::Public::columns().parent_value, nested::Public::columns().scoped_value];
        Ok(Query::<nested::Public>::with_dialect("Visible", SqlDialect::Sqlite)
            .OrderByDesc(group)?.try_to_sql()?.0)
    }
}

#[test]
fn b12_visibility_and_namespace_compatibility() -> anyhow::Result<()> {
    use visibility::nested::Public;
    let q = Query::<Public>::with_dialect("Visible", SqlDialect::Sqlite)
        .OrderByAsc(Public::columns().id)?.ThenByDesc(Public::columns().crate_value)?;
    assert_eq!(q.try_to_sql()?.0, "SELECT * FROM Visible ORDER BY Visible.Id ASC, Visible.CrateValue DESC");
    assert_eq!(visibility::restricted_orders()?, "SELECT * FROM Visible ORDER BY Visible.ParentValue DESC, Visible.ScopedValue DESC");
    assert_eq!(visibility::nested::private_order()?, "SELECT * FROM Visible ORDER BY Visible.PrivateValue ASC");

    #[derive(Entity, Debug)]
    #[table(name = "MethodCollision")]
    struct MethodCollision {
        #[key(name = "Id")] id: i32,
    }
    impl MethodCollision { fn columns() -> &'static str { "legacy method" } }
    assert_eq!(MethodCollision::columns(), "legacy method");
    assert_eq!(Query::<MethodCollision>::with_dialect("MethodCollision", SqlDialect::Sqlite)
        .OrderByAsc(<MethodCollision as OrderColumns>::columns().id)?.try_to_sql()?.0,
        "SELECT * FROM MethodCollision ORDER BY MethodCollision.Id ASC");
    #[derive(Entity, Debug)]
    #[table(name = "FieldCollision")]
    struct FieldCollision {
        #[key(name = "Id")] id: i32,
        #[column(name = "Columns")] columns: String,
    }
    let _: &'static str = FieldCollision::columns;
    assert_eq!(FieldCollision::columns, "Columns");
    assert_eq!(Query::<FieldCollision>::with_dialect("FieldCollision", SqlDialect::Sqlite)
        .OrderByDesc(<FieldCollision as OrderColumns>::columns().columns)?.try_to_sql()?.0,
        "SELECT * FROM FieldCollision ORDER BY FieldCollision.Columns DESC");
    Ok(())
}
