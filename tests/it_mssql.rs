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

#[derive(Entity, Debug)]
#[table(name = "EntityDeleteLegacy")]
struct EntityDeleteLegacy {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}
#[derive(Entity, Debug)]
#[table(name = "EntityDeleteLegacyPairs")]
struct EntityDeleteLegacyPair {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}
#[derive(Debug)]
struct ManualEntityDelete(i32);
impl rquery_orm::Entity for ManualEntityDelete {
    fn table() -> &'static rquery_orm::TableMeta { EntityDeleteLegacy::table() }
}
impl rquery_orm::FromRowNamed for ManualEntityDelete {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
}
impl rquery_orm::Validatable for ManualEntityDelete {
    fn validate(&self) -> Result<(), Vec<String>> { panic!("not used") }
}
impl rquery_orm::Persistable for ManualEntityDelete {
    fn build_insert(&self, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>, bool) { panic!("not used") }
    fn build_update(&self, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) { panic!("not used") }
    fn build_delete(&self, style: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) {
        use rquery_orm::Persistable;
        EntityDeleteLegacy { id: self.0, label: "stale".into() }.build_delete(style)
    }
    fn build_delete_by_key(_: rquery_orm::SqlParam, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) { panic!("not used") }
}
#[tokio::test]
#[ignore]
async fn mssql_delete_by_entity_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::Crud;
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<EntityDeleteLegacy>::new(db);
    repo.delete_by_entity_async(&EntityDeleteLegacy { id: 99, label: "stale".into() }).await?;
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(7,"First"),(17,"Second"),(71,"Third")]);
    for _ in 0..2 {
        repo.delete_by_entity_async(&EntityDeleteLegacy { id: 7, label: "stale".into() }).await?;
        let rows = repo.Select().OrderBy("Id").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(17,"Second"),(71,"Third")]);
    }
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    GenericRepository::<ManualEntityDelete>::new(db).delete_by_entity_async(&ManualEntityDelete(17)).await?;
    let rows = repo.Select().to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(71,"Third")]);
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<EntityDeleteLegacyPair>::new(db);
    // Existing (4,2) and (5,1) share different parts with (4,1).
    for (a,b) in [(4,99),(99,1)] {
        let _: () = repo.delete_by_entity_async(&EntityDeleteLegacyPair {a,b,label:"stale".into()}).await?;
        let rows = repo.Select().OrderBy("PartA, PartB").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.a,r.b,r.label.as_str())).collect::<Vec<_>>(),vec![(4,1,"North"),(4,2,"South"),(5,1,"East")]);
    }
    for _ in 0..2 {
        repo.delete_by_entity_async(&EntityDeleteLegacyPair { a:4,b:1,label:"stale".into() }).await?;
        let rows = repo.Select().OrderBy("PartA, PartB").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.a,r.b,r.label.as_str())).collect::<Vec<_>>(), vec![(4,2,"South"),(5,1,"East")]);
    }
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "GeneratedLegacy")]
struct GeneratedLegacy {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}
#[derive(Debug)]
struct ManualInsert(i32);
impl rquery_orm::Entity for ManualInsert {
    fn table() -> &'static rquery_orm::TableMeta { GeneratedLegacy::table() }
}
impl rquery_orm::FromRowNamed for ManualInsert {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("not used") }
}
impl rquery_orm::Validatable for ManualInsert {
    fn validate(&self) -> Result<(), Vec<String>> { assert_ne!(self.0, 99, "new terminal must not validate"); Ok(()) }
}
impl rquery_orm::Persistable for ManualInsert {
    fn build_insert(&self, style: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>, bool) {
        assert_ne!(self.0, 99, "new terminal must not call builder");
        use rquery_orm::Persistable;
        GeneratedLegacy { id: self.0, label: "Manual".into() }.build_insert(style)
    }
    fn build_update(&self, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) { panic!("not used") }
    fn build_delete(&self, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) { panic!("not used") }
    fn build_delete_by_key(_: rquery_orm::SqlParam, _: rquery_orm::PlaceholderStyle) -> (String, Vec<rquery_orm::SqlParam>) { panic!("not used") }
}
#[tokio::test]
#[ignore]
async fn mssql_generated_terminal_rejects_server_and_preserves_insert() -> anyhow::Result<()> {
    use rquery_orm::{Crud, Persistable, PlaceholderStyle, SqlParam, SqliteInsertError};
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<ManualInsert>::new(db);
    let error = repo.insert_returning_id_async(&ManualInsert(99)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::BackendUnsupported)));
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let reader = GenericRepository::<GeneratedLegacy>::new(db);
    assert!(reader.Select().to_list_async().await?.is_empty());
    let input = GeneratedLegacy { id: 7, label: "Normal".into() };
    let (sql, params, identity) = input.build_insert(PlaceholderStyle::AtP);
    assert_eq!(sql, "INSERT INTO GeneratedLegacy (Id, Label) VALUES (@P1, @P2)");
    assert_eq!(params,vec![SqlParam::I32(7),SqlParam::Text("Normal".into())]);
    assert!(!identity);
    let _: () = reader.insert_async(&input).await?;
    let _: () = repo.insert_async(&ManualInsert(17)).await?;
    let rows = reader.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|r|(r.id,r.label.as_str())).collect::<Vec<_>>(),vec![(7,"Normal"),(17,"Manual")]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "CompositeInsertLegacy")]
struct CompositeInsertLegacy {
    #[key(name = "PartA")]
    a: i32,
    #[key(name = "PartB")]
    b: i32,
    #[column(name = "Label")]
    label: String,
}
#[tokio::test]
#[ignore]
async fn mssql_explicit_composite_insert_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::{Crud, Persistable, PlaceholderStyle, SqlParam};
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<CompositeInsertLegacy>::new(db);
    let first = CompositeInsertLegacy { a:7,b:1,label:"North".into() };
    let second = CompositeInsertLegacy { a:7,b:2,label:"South".into() };
    let (sql,params,identity) = first.build_insert(PlaceholderStyle::AtP);
    assert_eq!(sql,"INSERT INTO CompositeInsertLegacy (PartA, PartB, Label) VALUES (@P1, @P2, @P3)");
    assert_eq!(params,vec![SqlParam::I32(7),SqlParam::I32(1),SqlParam::Text("North".into())]);
    assert!(!identity);
    let _: () = repo.insert_async(&first).await?;
    let _: () = repo.insert_async(&second).await?;
    let rows = repo.Select().OrderBy("PartA, PartB").to_list_async().await?;
    assert_eq!(rows.iter().map(|r|(r.a,r.b,r.label.as_str())).collect::<Vec<_>>(),vec![(7,1,"North"),(7,2,"South"),(17,1,"Seed")]);
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name="CompositeUpdateLegacy")]
struct CompositeUpdateLegacy {
    #[key(name="PartA")]
    a:i32,
    #[key(name="PartB")]
    b:i32,
    #[column(name="Label")]
    label:String,
}
#[tokio::test]
#[ignore]
async fn mssql_explicit_composite_update_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::{Crud,Persistable,PlaceholderStyle,SqlParam};
    let db = connect_mssql("localhost",1433,"tempdb","sa","YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<CompositeUpdateLegacy>::new(db);
    let changed = CompositeUpdateLegacy {a:7,b:2,label:"Updated".into()};
    let (sql,params) = changed.build_update(PlaceholderStyle::AtP);
    assert_eq!(sql,"UPDATE CompositeUpdateLegacy SET Label = @P1 WHERE PartA = @P2 AND PartB = @P3");
    assert_eq!(params,vec![SqlParam::Text("Updated".into()),SqlParam::I32(7),SqlParam::I32(2)]);
    let _: () = repo.update_async(&changed).await?;
    let rows = repo.Select().OrderBy("PartA, PartB").to_list_async().await?;
    assert_eq!(rows.iter().map(|r|(r.a,r.b,r.label.as_str())).collect::<Vec<_>>(),vec![(7,1,"North"),(7,2,"Updated"),(17,2,"East")]);
    for (a,b) in [(7,99),(99,2)] { let _: () = repo.update_async(&CompositeUpdateLegacy {a,b,label:"Missing".into()}).await?; }
    let _: () = repo.update_async(&changed).await?;
    let rows = repo.Select().OrderBy("PartA, PartB").to_list_async().await?;
    assert_eq!(rows.iter().map(|r|(r.a,r.b,r.label.as_str())).collect::<Vec<_>>(),vec![(7,1,"North"),(7,2,"Updated"),(17,2,"East")]);
    Ok(())
}
