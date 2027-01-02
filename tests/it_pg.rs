#[path = "support/inc_val_01.rs"]
mod inc_val_01;

#[tokio::test]
#[ignore]
async fn postgres_ordinary_validation_red() -> anyhow::Result<()> {
    inc_val_01::postgres_ordinary_validation_red().await
}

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
async fn pg_lookup_preserves_simple_key_keyless_and_composite_behavior() -> anyhow::Result<()> {
    use rquery_orm::SqlParam;
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupLegacy>::new(db);
    let row = repo.get_by_key_async(SqlParam::I32(7)).await?.expect("matching row");
    assert_eq!((row.id, row.label.as_str()), (7, "First"));
    assert!(repo.get_by_key_async(SqlParam::I32(99)).await?.is_none());
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupKeyless>::new(db);
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await.unwrap_err().to_string(), "no primary key metadata");
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<LookupComposite>::new(db);
    let row = repo.get_by_key_async(SqlParam::I32(4)).await?.expect("matching prefix");
    assert_eq!(row.a, 4);
    assert!([(1, "North"), (2, "South")].contains(&(row.b, row.label.as_str())));
    assert!(repo.get_by_key_async(SqlParam::I32(99)).await?.is_none());
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "UpdateLegacy")]
struct UpdateLegacy {
    #[column(name = "Label")]
    label: String,
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Quantity")]
    quantity: i32,
}

#[tokio::test]
#[ignore]
async fn pg_update_preserves_matching_row_and_missing_key_noop() -> anyhow::Result<()> {
    use rquery_orm::{Crud, SqlParam};
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<UpdateLegacy>::new(db);
    repo.update_async(&UpdateLegacy { label: "Changed".into(), id: 7, quantity: 23 }).await?;
    repo.update_async(&UpdateLegacy { label: "Missing".into(), id: 99, quantity: 12 }).await?;
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].id, rows[0].label.as_str(), rows[0].quantity), (7, "Changed", 23));
    assert_eq!((rows[1].id, rows[1].label.as_str(), rows[1].quantity), (17, "Second", 9));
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
async fn pg_delete_preserves_legacy_key_and_composite_prefix_behavior() -> anyhow::Result<()> {
    use rquery_orm::{Crud, SqlParam};
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<DeleteLegacy>::new(db);
    repo.delete_by_key_async(SqlParam::I32(99)).await?;
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id, r.label.as_str())).collect::<Vec<_>>(), vec![(7, "First"), (17, "Second"), (71, "Third")]);
    for _ in 0..2 {
        repo.delete_by_key_async(SqlParam::I32(7)).await?;
        let rows = repo.Select().OrderBy("Id").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.id, r.label.as_str())).collect::<Vec<_>>(), vec![(17, "Second"), (71, "Third")]);
    }
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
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
async fn pg_delete_by_entity_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::Crud;
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<EntityDeleteLegacy>::new(db);
    repo.delete_by_entity_async(&EntityDeleteLegacy { id: 99, label: "stale".into() }).await?;
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(7,"First"),(17,"Second"),(71,"Third")]);
    for _ in 0..2 {
        repo.delete_by_entity_async(&EntityDeleteLegacy { id: 7, label: "stale".into() }).await?;
        let rows = repo.Select().OrderBy("Id").to_list_async().await?;
        assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(17,"Second"),(71,"Third")]);
    }
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    GenericRepository::<ManualEntityDelete>::new(db).delete_by_entity_async(&ManualEntityDelete(17)).await?;
    let rows = repo.Select().to_list_async().await?;
    assert_eq!(rows.iter().map(|r| (r.id,r.label.as_str())).collect::<Vec<_>>(), vec![(71,"Third")]);
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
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
async fn pg_generated_terminal_rejects_server_and_preserves_insert() -> anyhow::Result<()> {
    use rquery_orm::{Crud, Persistable, PlaceholderStyle, SqlParam, SqliteInsertError};
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<ManualInsert>::new(db);
    let error = repo.insert_returning_id_async(&ManualInsert(99)).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteInsertError>(),Some(SqliteInsertError::BackendUnsupported)));
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let reader = GenericRepository::<GeneratedLegacy>::new(db);
    assert!(reader.Select().to_list_async().await?.is_empty());
    let input = GeneratedLegacy { id: 7, label: "Normal".into() };
    let (sql, params, identity) = input.build_insert(PlaceholderStyle::Dollar);
    assert_eq!(sql, "INSERT INTO GeneratedLegacy (Id, Label) VALUES ($1, $2)");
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
async fn pg_explicit_composite_insert_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::{Crud, Persistable, PlaceholderStyle, SqlParam};
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<CompositeInsertLegacy>::new(db);
    let first = CompositeInsertLegacy { a:7,b:1,label:"North".into() };
    let second = CompositeInsertLegacy { a:7,b:2,label:"South".into() };
    let (sql,params,identity) = first.build_insert(PlaceholderStyle::Dollar);
    assert_eq!(sql,"INSERT INTO CompositeInsertLegacy (PartA, PartB, Label) VALUES ($1, $2, $3)");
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
async fn pg_explicit_composite_update_preserves_legacy_contract() -> anyhow::Result<()> {
    use rquery_orm::{Crud,Persistable,PlaceholderStyle,SqlParam};
    let db = connect_postgres("localhost",5432,"tempdb","postgres","YourStrong!Passw0rd").await?;
    let repo = GenericRepository::<CompositeUpdateLegacy>::new(db);
    let changed = CompositeUpdateLegacy {a:7,b:2,label:"Updated".into()};
    let (sql,params) = changed.build_update(PlaceholderStyle::Dollar);
    assert_eq!(sql,"UPDATE CompositeUpdateLegacy SET Label = $1 WHERE PartA = $2 AND PartB = $3");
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

#[derive(Entity, Debug)]
#[table(name = "Linq04OrderRows")]
struct Linq04OrderRow {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Bucket")]
    bucket: i32,
    #[column(name = "Rank")]
    rank: i32,
}

#[tokio::test]
#[ignore]
async fn pg_linq04b_typed_order_returns_expected_rows() -> anyhow::Result<()> {
    use rquery_orm::{order_columns, query::OrderColumns};
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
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

#[path = "support/linq03a_native.rs"]
mod linq03a_native;

#[tokio::test]
#[ignore]
async fn pg_linq03a_count_any_native() -> anyhow::Result<()> {
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
    let db = connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
    linq03a_native::verify(db, rquery_orm::SqlDialect::Postgres).await
}

#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct ProjectionProbeServer {
    #[key(name = "ProbeId")] id: i32,
    #[column(name = "DisplayName")] name: String,
    #[column(name = "OptionalName")] optional: Option<String>,
    #[column(name = "Large")] large: i64,
    #[column(name = "Flag")] flag: bool,
    #[column(name = "OptionalId")] optional_id: Option<i32>,
    #[column(name = "OptionalLarge")] optional_large: Option<i64>,
    #[column(name = "OptionalFlag")] optional_flag: Option<bool>,
}
#[derive(rquery_orm::Projection, Debug, PartialEq)]
#[projection(entity = ProjectionProbeServer)]
struct ProjectionServerDto {
    id:i32, #[projection(source=name)] title:String, optional:Option<String>, large:i64, flag:bool,
    optional_id:Option<i32>, optional_large:Option<i64>, optional_flag:Option<bool>,
}
#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct ProjectionWrongLarge {
    #[key(name = "ProbeId")] id:i32,
    #[column(name = "Large")] large:i32,
}
#[derive(rquery_orm::Projection, Debug)]
#[projection(entity = ProjectionWrongLarge)]
struct ProjectionWrongLargeDto { large:i32 }

#[tokio::test]
#[ignore]
async fn pg_linq01a_projected_owned_dto() -> anyhow::Result<()> {
    use rquery_orm::query::{OrderColumns,ProjectionError};
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref()==Ok("true"),"requires isolated GitHub Actions service");
    let db=connect_postgres("localhost",5432,"tempdb","postgres","YourStrong!Passw0rd").await?;
    let repo=GenericRepository::<ProjectionProbeServer>::new(db);
    let values=repo.Select().Where(col!("ProjectionProbe.ProbeId").lt(rquery_orm::val!(3)))
        .OrderByAsc(ProjectionProbeServer::columns().id)?.Top(2).Select::<ProjectionServerDto>()?.to_list_async().await?;
    assert_eq!(values,vec![ProjectionServerDto{id:1,title:"Ana".into(),optional:Some("A".into()),large:3000000001,flag:true,optional_id:Some(11),optional_large:Some(4000000001),optional_flag:Some(false)},ProjectionServerDto{id:2,title:"Beto".into(),optional:None,large:-3000000001,flag:false,optional_id:None,optional_large:None,optional_flag:None}]);
    let first=repo.Select().Where(col!("ProjectionProbe.ProbeId").gt(rquery_orm::val!(2)))
        .OrderByAsc(ProjectionProbeServer::columns().id)?.Top(3).Select::<ProjectionServerDto>()?.to_single_async().await?;
    assert_eq!(first.map(|r|r.id),Some(3));
    assert!(matches!(repo.Select().Where(condition!(ProjectionProbeServer::id == 4)).Select::<ProjectionServerDto>()?.to_list_async().await,Err(ProjectionError::UnexpectedNull)));
    let wrong=GenericRepository::<ProjectionWrongLarge>::new(connect_postgres("localhost",5432,"tempdb","postgres","YourStrong!Passw0rd").await?);
    assert!(matches!(wrong.Select().Where(condition!(ProjectionWrongLarge::id == 1)).Select::<ProjectionWrongLargeDto>()?.to_list_async().await,Err(ProjectionError::TypeMismatch)));
    Ok(())
}
