use chrono::NaiveDate;
use rquery_orm::{
    col, condition, connect_mssql, Crud, Entity, GenericRepository, JoinType, QueryExecutor,
    SqlParam,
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
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    Ok(GenericRepository::<Employee>::new(db))
}

#[tokio::test]
#[ignore]
async fn it_mssql_select() -> anyhow::Result<()> {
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
        .Top(10)
        .to_list_async()
        .await?;

    assert_eq!(list.len(), 1);
    Ok(())
}

#[tokio::test]
#[ignore]
async fn it_mssql_insert() -> anyhow::Result<()> {
    let repo = repo().await?;

    let new_emp = Employee {
        employee_id: 2,
        first_name: "Ana".into(),
        country_id: "USA".into(),
        hire_date: NaiveDate::from_ymd_opt(2022, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
    };
    repo.insert_async(&new_emp).await?;

    let inserted = repo
        .Select()
        .Where(condition!(Employee::employee_id == 2))
        .to_single_async()
        .await?
        .unwrap();
    assert_eq!(inserted.first_name, "Ana");

    repo.delete_by_key_async(SqlParam::I32(2)).await?;
    Ok(())
}

#[tokio::test]
#[ignore]
async fn it_mssql_update() -> anyhow::Result<()> {
    let repo = repo().await?;

    let base = Employee {
        employee_id: 3,
        first_name: "Ana".into(),
        country_id: "USA".into(),
        hire_date: NaiveDate::from_ymd_opt(2022, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
    };
    repo.insert_async(&base).await?;

    let upd = Employee {
        first_name: "Ann".into(),
        ..base
    };
    repo.update_async(&upd).await?;

    let updated = repo
        .Select()
        .Where(condition!(Employee::employee_id == 3))
        .to_single_async()
        .await?
        .unwrap();
    assert_eq!(updated.first_name, "Ann");

    repo.delete_by_key_async(SqlParam::I32(3)).await?;
    Ok(())
}

#[tokio::test]
#[ignore]
async fn it_mssql_delete() -> anyhow::Result<()> {
    let repo = repo().await?;

    let emp = Employee {
        employee_id: 4,
        first_name: "Bob".into(),
        country_id: "USA".into(),
        hire_date: NaiveDate::from_ymd_opt(2022, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
    };
    repo.insert_async(&emp).await?;

    repo.delete_by_key_async(SqlParam::I32(4)).await?;
    let none = repo
        .Select()
        .Where(condition!(Employee::employee_id == 4))
        .to_list_async()
        .await?;
    assert_eq!(none.len(), 0);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "LookupLegacy")]
struct LookupLegacy {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "LookupLegacy")]
struct LookupKeyless {
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "LookupLegacyPairs")]
struct LookupComposite {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
#[ignore]
async fn mssql_lookup_preserves_simple_key_keyless_and_composite_behavior() -> anyhow::Result<()> {

    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupLegacy>::new(db);
    let row = repo.get_by_key_async(SqlParam::I32(7)).await?.expect("matching row");
    assert_eq!((row.id, row.label.as_str()), (7, "First"));
    assert!(repo.get_by_key_async(SqlParam::I32(99)).await?.is_none());
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupKeyless>::new(db);
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err().to_string(), "no primary key metadata");
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupComposite>::new(db);
    let row = repo.get_by_key_async(SqlParam::I32(4)).await?.expect("matching prefix");
    assert_eq!(row.a, 4);
    assert!([(1, "North"), (2, "South")].contains(&(row.b, row.label.as_str())));
    assert!(repo.get_by_key_async(SqlParam::I32(99)).await?.is_none());
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "DeleteLegacy")]
struct DeleteLegacy {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[derive(Entity, Debug)]
#[table(name = "DeleteLegacyPairs")]
struct DeleteLegacyPair {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
#[ignore]
async fn mssql_delete_preserves_legacy_key_and_composite_prefix_behavior() -> anyhow::Result<()> {
    use rquery_orm::{Crud, SqlParam};
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<DeleteLegacy>::new(db);
    repo.delete_by_key_async(SqlParam::I32(99)).await?;
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id, r.label.as_str())).collect::<Vec<_>>(), vec![(7, "First"), (17, "Second"), (71, "Third")]);
    for _ in 0..2 {
        repo.delete_by_key_async(SqlParam::I32(7)).await?;
        let rows = repo.Select().OrderBy("Id").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.id, r.label.as_str())).collect::<Vec<_>>(), vec![(17, "Second"), (71, "Third")]);
    }
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<DeleteLegacyPair>::new(db);
    // Historical server terminal uses only the first metadata key.
    repo.delete_by_key_async(SqlParam::I32(4)).await?;
    repo.delete_by_key_async(SqlParam::I32(4)).await?;
    let rows = repo.Select().OrderBy("PartA").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.a, r.b, r.label.as_str())).collect::<Vec<_>>(), vec![(5, 1, "East")]);
    Ok(())
}
