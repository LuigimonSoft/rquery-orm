#![allow(dead_code)]
use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, FromRowNamed, GenericRepository, Persistable, PlaceholderStyle, QueryExecutor, SqlParam, Validatable};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
const SECRET: &str = "synthetic-private-VAL-01";
const SECOND: &str = "synthetic-private-VAL-02";
#[derive(Entity, Debug, PartialEq)]
#[table(name = "IncVal01ComplementRecords", sqlite)]
struct Record {
    #[key(name = "Id")] id: i32,
    #[column(name = "Label", required, error_required = "synthetic-private-VAL-01")] label: String,
}
#[derive(Entity, Debug, PartialEq)]
#[table(name = "IncVal01ComplementAudit", sqlite)]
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
    if let Some(e) = physical.downcast_ref::<rquery_orm::SqliteInsertError>() {
        assert!(matches!(e, rquery_orm::SqliteInsertError::ConstraintViolation));
    } else if let Some(e) = physical.downcast_ref::<tokio_postgres::Error>() {
        assert_eq!(e.code(), Some(&tokio_postgres::error::SqlState::UNIQUE_VIOLATION));
    } else if let Some(e) = physical.downcast_ref::<tiberius::error::Error>() {
        assert!(matches!(e, tiberius::error::Error::Server(e) if e.code() == 2627 || e.code() == 2601));
    } else { panic!("expected native constraint classification"); }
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
struct Directory(std::path::PathBuf);
impl Drop for Directory { fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);} }
pub(super) async fn sqlite_validation_complement_red()->anyhow::Result<()> {
    let path=std::env::temp_dir().join(format!("rquery-val-complement-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    std::fs::create_dir(&path)?; let dir=Directory(path); let file=dir.0.join("test.sqlite");
    let db=connect_sqlite(&file).await?; let DatabaseRef::Sqlite(conn)=db else {anyhow::bail!("expected SQLite")};
    conn.execute_batch("CREATE TABLE IncVal01ComplementRecords(Id INTEGER PRIMARY KEY,Label TEXT NOT NULL); CREATE TABLE IncVal01ComplementAudit(Id INTEGER PRIMARY KEY,Kind TEXT NOT NULL); CREATE TRIGGER vi AFTER INSERT ON IncVal01ComplementRecords BEGIN INSERT INTO IncVal01ComplementAudit(Kind) VALUES('insert'); END; CREATE TRIGGER vu AFTER UPDATE ON IncVal01ComplementRecords BEGIN INSERT INTO IncVal01ComplementAudit(Kind) VALUES('update'); END;").await?;
    let reader=GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone())); let audit=GenericRepository::<Audit>::new(DatabaseRef::Sqlite(conn.clone())); let manual=GenericRepository::<Manual>::new(DatabaseRef::Sqlite(conn.clone()));
    let native=rusqlite::Connection::open(&file)?;
    assert_eq!(native.execute("INSERT INTO IncVal01ComplementRecords VALUES(99,'')",[])?,1);
    state(&reader,&audit,vec![row(99,"")],&["insert"]).await?;
    native.execute("UPDATE IncVal01ComplementRecords SET Label='before' WHERE Id=99",[])?;
    assert_eq!(native.execute("UPDATE IncVal01ComplementRecords SET Label='' WHERE Id=99",[])?,1);
    state(&reader,&audit,vec![row(99,"")],&["insert","update","update"]).await?;
    native.execute_batch("DELETE FROM IncVal01ComplementRecords; DELETE FROM IncVal01ComplementAudit;")?; drop(native);
    let errors=controls(&reader,&audit,&manual).await?;
    conn.close().await?; drop(reader);drop(audit);drop(manual);
    let db=connect_sqlite(&file).await?; let DatabaseRef::Sqlite(conn)=db else {anyhow::bail!("expected SQLite")};
    state(&GenericRepository::<Record>::new(DatabaseRef::Sqlite(conn.clone())),&GenericRepository::<Audit>::new(DatabaseRef::Sqlite(conn.clone())),final_rows(),FINAL_KINDS).await?;
    conn.close().await?; std::fs::remove_dir_all(&dir.0)?;
    eprintln!("CONTROL SQLite passed"); oracle(errors); Ok(())
}

// CI-only adapter: the existing job owns a disposable PostgreSQL 16 service.
const PG_PASSWORD: &str = "YourStrong!Passw0rd"; // Existing synthetic CI fixture credential.
#[derive(Clone, Copy)]
struct Server;
impl Server {
    async fn connect(self)->anyhow::Result<DatabaseRef>{
        anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref()==Ok("true"), "requires isolated GitHub Actions PostgreSQL service");
        let db=rquery_orm::connect_postgres("localhost",5432,"tempdb","postgres",PG_PASSWORD).await?;
        let DatabaseRef::Postgres(client)=&db else {anyhow::bail!("expected PostgreSQL")};
        let version:String=client.query_one("SHOW server_version_num",&[]).await?.get(0);
        anyhow::ensure!(version.parse::<u32>()?/10000==16,"expected PostgreSQL 16 CI service");
        Ok(db)
    }
    fn sql(self,sql:&str)->anyhow::Result<()> {
        anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref()==Ok("true"), "requires isolated GitHub Actions PostgreSQL service");
        let out=std::process::Command::new("psql").args(["-X","-w","-h","localhost","-p","5432","-U","postgres","-d","tempdb","-v","ON_ERROR_STOP=1","-c",sql]).env("PGPASSWORD",PG_PASSWORD).output()?;
        anyhow::ensure!(out.status.success(),"native fixture command failed: {}",out.status); Ok(())
    }
    fn setup(self)->anyhow::Result<()> {
        self.sql("BEGIN; CREATE TABLE IncVal01ComplementRecords(Id INTEGER PRIMARY KEY,Label TEXT NOT NULL); CREATE TABLE IncVal01ComplementAudit(Id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY,Kind TEXT NOT NULL); CREATE FUNCTION inc_val_01_complement_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN INSERT INTO IncVal01ComplementAudit(Kind) VALUES(lower(TG_OP)); RETURN NEW; END; $$; CREATE TRIGGER inc_val_01_complement_trigger AFTER INSERT OR UPDATE ON IncVal01ComplementRecords FOR EACH ROW EXECUTE FUNCTION inc_val_01_complement_audit(); COMMIT;")
    }
    fn cleanup(self)->anyhow::Result<()> { self.sql("BEGIN; DROP TABLE IncVal01ComplementRecords; DROP TABLE IncVal01ComplementAudit; DROP FUNCTION inc_val_01_complement_audit(); COMMIT;") }
}
async fn server_controls(s:Server)->anyhow::Result<Errors>{
    let reader=GenericRepository::<Record>::new(s.connect().await?); let audit=GenericRepository::<Audit>::new(s.connect().await?); let manual=GenericRepository::<Manual>::new(s.connect().await?);
    s.sql("INSERT INTO IncVal01ComplementRecords(Id,Label) VALUES(99,'');")?;
    state(&reader,&audit,vec![row(99,"")],&["insert"]).await?;
    s.sql("UPDATE IncVal01ComplementRecords SET Label='before' WHERE Id=99;")?;
    s.sql("UPDATE IncVal01ComplementRecords SET Label='' WHERE Id=99;")?;
    state(&reader,&audit,vec![row(99,"")],&["insert","update","update"]).await?;
    s.sql("DELETE FROM IncVal01ComplementRecords; DELETE FROM IncVal01ComplementAudit;")?;
    let errors=controls(&reader,&audit,&manual).await?;
    drop(reader);drop(audit);drop(manual);
    state(&GenericRepository::<Record>::new(s.connect().await?),&GenericRepository::<Audit>::new(s.connect().await?),final_rows(),FINAL_KINDS).await?;
    Ok(errors)
}
struct ServerCleanup(Option<Server>);
impl Drop for ServerCleanup { fn drop(&mut self) { if let Some(s)=self.0 { if s.cleanup().is_err() { eprintln!("CLEANUP FAILED: discard dedicated database before reuse"); } } } }
async fn server_red(s:Server)->anyhow::Result<()> {
    drop(s.connect().await?); // Verify the CI service before creating objects.
    s.setup()?;
    let mut guard=ServerCleanup(Some(s));
    let result=server_controls(s).await;
    s.cleanup()?; guard.0=None;
    let errors=result?;
    eprintln!("CONTROL server passed"); oracle(errors); Ok(())
}
pub(super) async fn postgres_ordinary_validation_red()->anyhow::Result<()> {server_red(Server).await}
