use rquery_orm::{
    col, condition, connect_postgres, DatabaseRef, Entity, GenericRepository, JoinType,
    QueryExecutor,
};

#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "EmployeeId")]
    pub employee_id: i32,
    #[column(name = "FirstName")]
    pub first_name: String,
    #[column(name = "CountryId")]
    pub country_id: String,
    #[column(name = "HireDate")]
    pub hire_date: chrono::NaiveDateTime,
}

async fn repo() -> anyhow::Result<GenericRepository<Employee>> {
    let db = connect_postgres(
        "localhost",
        5432,
        "tempdb",
        "postgres",
        "YourStrong!Passw0rd",
    )
    .await?;
    if let DatabaseRef::Postgres(client) = &db {
        client.batch_execute(include_str!("pg_setup.sql")).await?;
    }
    Ok(GenericRepository::<Employee>::new(db))
}

#[tokio::test]
#[ignore]
async fn it_pg_select_chain() -> anyhow::Result<()> {
    let repo = repo().await?;

    let list = repo
        .Select()
        .Join(
            JoinType::Left,
            "Countries C",
            col!("Employees.CountryId").eq(col!("C.CountryId")),
        )
        .Where(condition!(Employee::country_id == "Mex"))
        .OrderBy("Employees.HireDate DESC")
        .Top(1)
        .to_list_async()
        .await?;

    assert_eq!(list.len(), 1);
    assert_eq!(list[0].first_name, "Ana");

    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "Employees", sqlite)]
struct DictionaryBackendProbe {
    #[key(name = "EmployeeId")]
    id: i32,
}

#[tokio::test]
#[ignore]
async fn dictionary_sqlite_dialect_rejects_real_postgres_backend_even_with_zero_limit() -> anyhow::Result<()> {
    use rquery_orm::{Query, SqlDialect};
    use std::sync::Arc;
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let error = Query::<DictionaryBackendProbe>::with_dialect("Employees", SqlDialect::Sqlite)
        .with_db(Arc::new(db)).Top(0).ToDictionaryKeyIntAsync().await.unwrap_err();
    assert!(error.to_string().contains("dialect and database backend do not match"), "{error}");
    Ok(())
}
