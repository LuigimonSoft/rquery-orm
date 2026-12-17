use chrono::NaiveDate;
use rquery_orm::{
    col, condition, connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, JoinType,
    QueryExecutor, SqlParam,
};

#[derive(Entity, Debug, Clone, PartialEq)]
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

async fn repo() -> anyhow::Result<GenericRepository<Employee>> {
    let db = connect_sqlite(":memory:").await?;
    match &db {
        DatabaseRef::Sqlite(conn) => conn.execute_batch(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sqlite_setup.sql"))).await?,
        _ => anyhow::bail!("expected SQLite connection"),
    }
    Ok(GenericRepository::new(db))
}

fn employee(id: i32, name: &str) -> Employee {
    Employee {
        employee_id: id,
        first_name: name.into(),
        country_id: "USA".into(),
        hire_date: NaiveDate::from_ymd_opt(2022, 1, 1)
            .unwrap().and_hms_opt(0, 0, 0).unwrap(),
    }
}

#[tokio::test]
async fn it_sqlite_select() -> anyhow::Result<()> {
    let repo = repo().await?;
    let list = repo.Select()
        .Join(JoinType::Left, "Countries C",
            col!("Employees.CountryId").eq(col!("C.CountryId")))
        .Where(condition!(Employee::country_id == "Mex"))
        .OrderBy("Employees.HireDate DESC").Top(1)
        .to_list_async().await?;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].first_name, "Ana");
    Ok(())
}

#[tokio::test]
async fn it_sqlite_insert() -> anyhow::Result<()> {
    let repo = repo().await?;
    let emp = employee(10, "Ana");
    repo.insert_async(&emp).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(10)).await?, Some(emp));
    Ok(())
}

#[tokio::test]
async fn it_sqlite_update() -> anyhow::Result<()> {
    let repo = repo().await?;
    let mut emp = employee(10, "Ana");
    repo.insert_async(&emp).await?;
    emp.first_name = "Ann".into();
    repo.update_async(&emp).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(10)).await?, Some(emp));
    assert_eq!(repo.get_by_key_async(SqlParam::I32(1)).await?.unwrap().first_name, "Luis");
    Ok(())
}

#[tokio::test]
async fn it_sqlite_delete() -> anyhow::Result<()> {
    let repo = repo().await?;
    let emp = employee(10, "Bob");
    repo.insert_async(&emp).await?;
    repo.delete_by_key_async(SqlParam::I32(10)).await?;
    assert!(repo.get_by_key_async(SqlParam::I32(10)).await?.is_none());
    assert!(repo.get_by_key_async(SqlParam::I32(1)).await?.is_some());
    repo.insert_async(&emp).await?;
    repo.delete_by_entity_async(&emp).await?;
    assert!(repo.get_by_key_async(SqlParam::I32(10)).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn it_sqlite_binds_sql_looking_values() -> anyhow::Result<()> {
    let repo = repo().await?;
    let payload = "O'Connor'; DROP TABLE Employees; --";
    let emp = employee(10, payload);
    repo.insert_async(&emp).await?;
    let rows = repo.Select().Where(condition!(Employee::first_name == payload))
        .to_list_async().await?;
    assert_eq!(rows, vec![emp]);
    assert_eq!(repo.Select().to_list_async().await?.len(), 4);
    Ok(())
}

#[tokio::test]
async fn it_sqlite_memory_isolation() -> anyhow::Result<()> {
    let first = repo().await?;
    let second = repo().await?;
    first.insert_async(&employee(10, "Isolated")).await?;
    assert!(second.get_by_key_async(SqlParam::I32(10)).await?.is_none());
    Ok(())
}
