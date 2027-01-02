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

mod inc_val_01_red {
    use rquery_orm::{connect_mssql, Crud, DatabaseRef, Entity, FromRowNamed, GenericRepository, Persistable, PlaceholderStyle, QueryExecutor, SqlParam, Validatable};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    const SECRET: &str = "synthetic-private-VAL-01";
    const SECOND: &str = "synthetic-private-VAL-02";
    #[derive(Entity, Debug, PartialEq)]
    #[table(name = "IncVal01Red55c37364Records", sqlite)]
    struct Record {
        #[key(name = "Id")] id: i32,
        #[column(name = "Label", required, error_required = "synthetic-private-VAL-01")] label: String,
    }
    #[derive(Entity, Debug, PartialEq)]
    #[table(name = "IncVal01Red55c37364Audit", sqlite)]
    struct Audit { #[key(name = "Id")] id: i32, #[column(name = "Kind")] kind: String }
    fn row(id: i32, label: &str) -> Record { Record { id, label: label.into() } }
    #[derive(Clone, Copy)]
    enum Mode { Derived, Empty, Multiple }
    struct Manual { value: Record, mode: Mode, calls: AtomicUsize, inserts: AtomicUsize, updates: AtomicUsize }
    impl Manual {
        fn new(value: Record, mode: Mode) -> Self { Self { value, mode, calls: AtomicUsize::new(0), inserts: AtomicUsize::new(0), updates: AtomicUsize::new(0) } }
        fn counts(&self, i: usize, u: usize) { assert_eq!((self.calls.load(SeqCst), self.inserts.load(SeqCst), self.updates.load(SeqCst)), (1,i,u)); }
    }
    impl Entity for Manual { fn table() -> &'static rquery_orm::TableMeta { Record::table() } }
    impl FromRowNamed for Manual {
        fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { unreachable!() }
        fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { unreachable!() }
        fn supports_sqlite() -> bool { true }
    }
    impl Validatable for Manual {
        fn validate(&self) -> Result<(), Vec<String>> { self.calls.fetch_add(1, SeqCst); match self.mode { Mode::Derived => self.value.validate(), Mode::Empty => Err(vec![]), Mode::Multiple => Err(vec![SECRET.into(), SECOND.into()]) } }
    }
    impl Persistable for Manual {
        fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> { self.inserts.fetch_add(1, SeqCst); self.value.sqlite_insert_values() }
        fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> { self.updates.fetch_add(1, SeqCst); self.value.sqlite_update_values() }
        fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool) { self.inserts.fetch_add(1, SeqCst); self.value.build_insert(style) }
        fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>) { self.updates.fetch_add(1, SeqCst); self.value.build_update(style) }
        fn build_delete(&self, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { unreachable!() }
        fn build_delete_by_key(_: SqlParam, _: PlaceholderStyle) -> (String, Vec<SqlParam>) { unreachable!() }
    }
    type Errors = Vec<(&'static str, anyhow::Error)>;
    async fn state(reader: &GenericRepository<Record>, audit: &GenericRepository<Audit>, rows: Vec<Record>, kinds: &[&str]) -> anyhow::Result<()> {
        assert_eq!(reader.Select().OrderBy("Id").to_list_async().await?, rows);
        let actual = audit.Select().OrderBy("Id").to_list_async().await?;
        assert_eq!(actual.iter().map(|a| a.kind.as_str()).collect::<Vec<_>>(), kinds);
        Ok(())
    }
    async fn controls(reader: &GenericRepository<Record>, audit: &GenericRepository<Audit>, manual: &GenericRepository<Manual>) -> anyhow::Result<Errors> {
        state(reader,audit,vec![],&[]).await?;
        assert_eq!(row(1, "").validate(), Err(vec![SECRET.into()]));
        assert!(row(1,"valid").validate().is_ok());
        assert_eq!(Manual::new(row(1,"valid"),Mode::Empty).validate(),Err(vec![]));
        assert_eq!(Manual::new(row(1,"valid"),Mode::Multiple).validate(),Err(vec![SECRET.into(),SECOND.into()]));
        let mut errors = vec![];
        errors.push(("direct INSERT",reader.insert_async(&row(1,"")).await.unwrap_err()));
        state(reader,audit,vec![],&[]).await?;
        for (mode,name) in [(Mode::Derived,"manual INSERT"),(Mode::Empty,"empty INSERT"),(Mode::Multiple,"multiple INSERT")] {
            let bad=Manual::new(row(1,if matches!(mode,Mode::Derived) {""} else {"valid"}),mode);
            errors.push((name,manual.insert_async(&bad).await.unwrap_err())); bad.counts(0,0);
            state(reader,audit,vec![],&[]).await?;
        }
        let good=Manual::new(row(1,"valid"),Mode::Derived);
        manual.insert_async(&good).await?; good.counts(1,0);
        state(reader,audit,vec![row(1,"valid")],&["insert"]).await?;
        errors.push(("direct UPDATE",reader.update_async(&row(1,"")).await.unwrap_err()));
        state(reader,audit,vec![row(1,"valid")],&["insert"]).await?;
        for (mode,name) in [(Mode::Derived,"manual UPDATE"),(Mode::Empty,"empty UPDATE"),(Mode::Multiple,"multiple UPDATE")] {
            let bad=Manual::new(row(1,if matches!(mode,Mode::Derived) {""} else {"valid"}),mode);
            errors.push((name,manual.update_async(&bad).await.unwrap_err())); bad.counts(0,0);
            state(reader,audit,vec![row(1,"valid")],&["insert"]).await?;
        }
        let good=Manual::new(row(1,"changed"),Mode::Derived);
        manual.update_async(&good).await?; good.counts(0,1);
        state(reader,audit,vec![row(1,"changed")],&["insert","update"]).await?;
        reader.insert_async(&row(2,"direct")).await?;
        reader.update_async(&row(2,"direct changed")).await?;
        state(reader,audit,vec![row(1,"changed"),row(2,"direct changed")],&["insert","update","insert","update"]).await?;
        let physical=reader.insert_async(&row(1,"duplicate")).await.unwrap_err();
        assert!(physical.downcast_ref::<rquery_orm::EntityValidationError>().is_none());
        let native = physical.downcast_ref::<tiberius::error::Error>().expect("native MSSQL error");
        assert!(matches!(native, tiberius::error::Error::Server(e) if e.code() == 2627 || e.code() == 2601));
        assert!(!physical.to_string().contains(SECRET));
        assert_ne!(physical.to_string(),"Entity validation failed");
        state(reader,audit,vec![row(1,"changed"),row(2,"direct changed")],&["insert","update","insert","update"]).await?;
        Ok(errors)
    }
    fn oracle(errors: Errors) {
        assert_eq!(errors.len(),8);
        let mut failures=vec![];
        for (name,e) in errors {
            assert_eq!(e.downcast_ref::<rquery_orm::EntityValidationError>(), Some(&rquery_orm::EntityValidationError::Rejected), "{name}");
            let typed = e.downcast_ref::<rquery_orm::EntityValidationError>().unwrap();
            assert!(std::error::Error::source(typed).is_none(), "{name}");
            let surfaces=[("Display",format!("{}",e)),("alternate Display",format!("{:#}",e)),("Debug",format!("{:?}",e)),("alternate Debug",format!("{:#?}",e))];
            for (surface,value) in surfaces {
                let clean=!value.contains(SECRET)&&!value.contains(SECOND);
                let fixed=surface!="Display"||value=="Entity validation failed";
                eprintln!("ORACLE {name} {surface}: clean={clean} fixed={fixed}");
                if !clean||!fixed { failures.push(format!("{name} {surface}")); }
            }
            let clean=e.chain().all(|c| !format!("{} {:?}",c,c).contains(SECRET)&&!format!("{} {:?}",c,c).contains(SECOND));
            let count=e.chain().count();
            eprintln!("ORACLE {name} chain: clean={clean} count={count}");
            if !clean||count!=1 { failures.push(format!("{name} chain")); }
        }
        assert!(failures.is_empty(),"RED ordinary validation contract: {failures:?}");
    }
    const FINAL_KINDS: &[&str]=&["insert","update","insert","update"];
    fn final_rows()->Vec<Record>{vec![row(1,"changed"),row(2,"direct changed")]}
    // Use the existing CI service connection settings, not a new credential.
    async fn connect() -> anyhow::Result<DatabaseRef> {
        connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await
    }
    async fn sql(db: &DatabaseRef, statement: &str) -> anyhow::Result<()> {
        let DatabaseRef::Mssql(client) = db else { anyhow::bail!("expected MSSQL") };
        client.lock().await.simple_query(statement).await?.into_results().await?;
        Ok(())
    }
    const SETUP: &str = "SET XACT_ABORT ON;
    BEGIN TRANSACTION;
    CREATE TABLE dbo.IncVal01Red55c37364Records(Id INT PRIMARY KEY, Label NVARCHAR(200) NOT NULL);
    CREATE TABLE dbo.IncVal01Red55c37364Audit(Id INT IDENTITY PRIMARY KEY, Kind NVARCHAR(10) NOT NULL);
    EXEC('CREATE TRIGGER dbo.IncVal01Red55c37364Insert ON dbo.IncVal01Red55c37364Records AFTER INSERT AS BEGIN SET NOCOUNT ON; INSERT INTO dbo.IncVal01Red55c37364Audit(Kind) SELECT ''insert'' FROM inserted; END');
    EXEC('CREATE TRIGGER dbo.IncVal01Red55c37364Update ON dbo.IncVal01Red55c37364Records AFTER UPDATE AS BEGIN SET NOCOUNT ON; INSERT INTO dbo.IncVal01Red55c37364Audit(Kind) SELECT ''update'' FROM inserted; END');
    COMMIT;";
    const CLEANUP: &str = "DROP TABLE dbo.IncVal01Red55c37364Records; DROP TABLE dbo.IncVal01Red55c37364Audit;";
    async fn server_controls(native: &DatabaseRef) -> anyhow::Result<Errors> {
        let reader=GenericRepository::<Record>::new(connect().await?);
        let audit=GenericRepository::<Audit>::new(connect().await?);
        let manual=GenericRepository::<Manual>::new(connect().await?);
        sql(native,"INSERT INTO dbo.IncVal01Red55c37364Records(Id,Label) VALUES(99,'');").await?;
        state(&reader,&audit,vec![row(99,"")],&["insert"]).await?;
        sql(native,"UPDATE dbo.IncVal01Red55c37364Records SET Label='before' WHERE Id=99;").await?;
        sql(native,"UPDATE dbo.IncVal01Red55c37364Records SET Label='' WHERE Id=99;").await?;
        state(&reader,&audit,vec![row(99,"")],&["insert","update","update"]).await?;
        sql(native,"DELETE FROM dbo.IncVal01Red55c37364Records; DELETE FROM dbo.IncVal01Red55c37364Audit;").await?;
        let errors=controls(&reader,&audit,&manual).await?;
        drop(reader);drop(audit);drop(manual);
        state(&GenericRepository::<Record>::new(connect().await?),&GenericRepository::<Audit>::new(connect().await?),final_rows(),FINAL_KINDS).await?;
        Ok(errors)
    }
    #[tokio::test]
    #[ignore]
    async fn mssql_ordinary_validation_red()->anyhow::Result<()> {
        anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref()==Ok("true"), "requires isolated GitHub Actions MSSQL service");
        let native=connect().await?;
        // Never drop pre-existing objects: CREATE must succeed before cleanup is armed.
        sql(&native,SETUP).await?;
        let result=server_controls(&native).await;
        sql(&native,CLEANUP).await?;
        let errors=result?;
        eprintln!("CONTROL server passed");
        oracle(errors);
        Ok(())
    }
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
async fn mssql_linq04b_typed_order_returns_expected_rows() -> anyhow::Result<()> {
    use rquery_orm::{order_columns, query::OrderColumns};
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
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
async fn mssql_linq03a_count_any_native() -> anyhow::Result<()> {
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
    let db = connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
    linq03a_native::verify(db, rquery_orm::SqlDialect::Mssql).await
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
async fn mssql_linq01a_projected_owned_dto() -> anyhow::Result<()> {
    use rquery_orm::query::{OrderColumns,ProjectionError};
    anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref()==Ok("true"),"requires isolated GitHub Actions service");
    let db=connect_mssql("localhost",1433,"tempdb","sa","YourStrong!Passw0rd").await?;
    let repo=GenericRepository::<ProjectionProbeServer>::new(db);
    let values=repo.Select().Where(col!("ProjectionProbe.ProbeId").lt(rquery_orm::val!(3)))
        .OrderByAsc(ProjectionProbeServer::columns().id)?.Top(2).Select::<ProjectionServerDto>()?.to_list_async().await?;
    assert_eq!(values,vec![ProjectionServerDto{id:1,title:"Ana".into(),optional:Some("A".into()),large:3000000001,flag:true,optional_id:Some(11),optional_large:Some(4000000001),optional_flag:Some(false)},ProjectionServerDto{id:2,title:"Beto".into(),optional:None,large:-3000000001,flag:false,optional_id:None,optional_large:None,optional_flag:None}]);
    let first=repo.Select().Where(col!("ProjectionProbe.ProbeId").gt(rquery_orm::val!(2)))
        .OrderByAsc(ProjectionProbeServer::columns().id)?.Top(3).Select::<ProjectionServerDto>()?.to_single_async().await?;
    assert_eq!(first.map(|r|r.id),Some(3));
    assert!(matches!(repo.Select().Where(condition!(ProjectionProbeServer::id == 4)).Select::<ProjectionServerDto>()?.to_list_async().await,Err(ProjectionError::UnexpectedNull)));
    let wrong=GenericRepository::<ProjectionWrongLarge>::new(connect_mssql("localhost",1433,"tempdb","sa","YourStrong!Passw0rd").await?);
    assert!(matches!(wrong.Select().Where(condition!(ProjectionWrongLarge::id == 1)).Select::<ProjectionWrongLargeDto>()?.to_list_async().await,Err(ProjectionError::TypeMismatch)));
    Ok(())
}
