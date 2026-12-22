//! Private unit-test child of generic_repository. Never compiled in production.
//! Candidate only: compile and independent review required before any execution.
use super::execute;
#[path = "tx001_oracle.rs"]
mod oracle;
use oracle::{Context, Session, Preflight, Isolation, Read, ReadPhase, Row, Event, Stage, Evidence, Terminal, Remote};
use crate::{DatabaseRef, Entity, GenericRepository, Persistable, PlaceholderStyle, QueryExecutor, SqlParam, Validatable};
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;
use tokio_util::compat::TokioAsyncWriteCompatExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Engine { Pg, Ms }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure { Configuration, Acquire, Preflight, Fixture, BeginUnknown, Validation, Mapping, Insert, Count, Observation, RollbackUnknown, CommitUnknown, Owner, Deadline, Uncertain, LocalClosure, Oracle }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallbackError { Deliberate, Scoped(Failure) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case { Commit, RollbackCallback }
#[derive(Entity, Debug)]
#[table(name = "rquery_tx_probe")]
struct Probe { #[key(name = "id")] id: i32, #[column(name = "label")] label: String }
struct Target { engine: Engine, host: String, port: u16, database: String, user: String, password: String }
const LIMIT: Duration = Duration::from_secs(15);
fn target(engine: Engine, case: Case) -> Result<Target, Failure> {
    let read = |k: &str| std::env::var(k).map_err(|_| Failure::Configuration);
    if read("TX001_CONFIRM_DISPOSABLE")? != "yes" { return Err(Failure::Configuration); }
    let suffix = match (engine, case) { (Engine::Pg, Case::Commit)=>"PG_COMMIT", (Engine::Pg, Case::RollbackCallback)=>"PG_ROLLBACK", (Engine::Ms, Case::Commit)=>"MS_COMMIT", (Engine::Ms, Case::RollbackCallback)=>"MS_ROLLBACK" };
    let database = read(&format!("TX001_DATABASE_{suffix}"))?;
    let mut names = std::collections::HashSet::new();
    for key in ["PG_COMMIT", "PG_ROLLBACK", "MS_COMMIT", "MS_ROLLBACK"] {
        if !names.insert(read(&format!("TX001_DATABASE_{key}"))?) { return Err(Failure::Configuration); }
    }
    if !database.starts_with("rquery_tx001_") || !database.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') { return Err(Failure::Configuration); }
    Ok(Target { engine, host: read("TX001_HOST")?, port: read("TX001_PORT")?.parse().map_err(|_| Failure::Configuration)?, database, user: read("TX001_USER")?, password: read("TX001_PASSWORD")? })
}
// No legacy constructors, no trust_cert, no invalid-cert/name flags, no fallback.
// Default platform trust; provision test CA and matching DNS externally.
async fn acquire(t: &Target) -> Result<(Arc<DatabaseRef>, Option<tokio::task::JoinHandle<Result<(), tokio_postgres::Error>>>), Failure> {
    timeout(LIMIT, async {
        match t.engine {
            Engine::Pg => {
                let mut c = tokio_postgres::Config::new();
                c.host(&t.host).port(t.port).dbname(&t.database).user(&t.user).password(&t.password).ssl_mode(tokio_postgres::config::SslMode::Require);
                let tls = native_tls::TlsConnector::builder().build().map_err(|_| Failure::Acquire)?;
                let (client, connection) = c.connect(postgres_native_tls::MakeTlsConnector::new(tls)).await.map_err(|_| Failure::Acquire)?;
                let transport = tokio::spawn(connection);
                Ok((Arc::new(DatabaseRef::Postgres(Arc::new(client))), Some(transport)))
            }
            Engine::Ms => {
                let mut c = tiberius::Config::new();
                c.host(&t.host); c.port(t.port); c.database(&t.database);
                c.authentication(tiberius::AuthMethod::sql_server(&t.user, &t.password));
                c.encryption(tiberius::EncryptionLevel::Required);
                let tcp = tokio::net::TcpStream::connect((&*t.host, t.port)).await.map_err(|_| Failure::Acquire)?;
                let client = tiberius::Client::connect(c, tcp.compat_write()).await.map_err(|_| Failure::Acquire)?;
                Ok((Arc::new(DatabaseRef::Mssql(Arc::new(tokio::sync::Mutex::new(client)))), None))
            }
        }
    }).await.map_err(|_| Failure::Acquire)?
}
#[derive(Debug, PartialEq, Eq)]
struct Identity { id: i32, lifetime: String, database: String, encrypted: bool, rcsi: Option<bool> }
// Direct driver reads ONLY for native session metadata, never fixture INSERTs.
async fn preflight(db: &Arc<DatabaseRef>, t: &Target) -> Result<Identity, Failure> {
    timeout(LIMIT, async {
        match db.as_ref() {
            DatabaseRef::Postgres(pg) => {
                let r = pg.query_one("SELECT current_database()::text, pg_backend_pid(), backend_start::text, ssl, current_setting('transaction_isolation') FROM pg_stat_activity JOIN pg_stat_ssl USING(pid) WHERE pg_stat_activity.pid=pg_backend_pid()", &[]).await.map_err(|_| Failure::Preflight)?;
                let name: String = r.try_get(0).map_err(|_| Failure::Preflight)?;
                let ssl: bool = r.try_get(3).map_err(|_| Failure::Preflight)?;
                let iso: String = r.try_get(4).map_err(|_| Failure::Preflight)?;
                if name != t.database || !ssl || iso != "read committed" { return Err(Failure::Preflight); }
                Ok(Identity { id:r.try_get(1).map_err(|_| Failure::Preflight)?, lifetime:r.try_get(2).map_err(|_| Failure::Preflight)?, database:name, encrypted:ssl, rcsi:None })
            }
            DatabaseRef::Mssql(ms) => {
                let mut c = ms.lock().await;
                let r = c.simple_query("SELECT DB_NAME(), CAST(@@SPID AS int), CONVERT(varchar(33),s.login_time,126), c.encrypt_option, CAST(s.transaction_isolation_level AS int), CAST(d.is_read_committed_snapshot_on AS int) FROM sys.dm_exec_sessions s JOIN sys.dm_exec_connections c ON c.session_id=s.session_id JOIN sys.databases d ON d.database_id=DB_ID() WHERE s.session_id=@@SPID").await.map_err(|_| Failure::Preflight)?.into_row().await.map_err(|_| Failure::Preflight)?.ok_or(Failure::Preflight)?;
                let name = r.try_get::<&str,_>(0).map_err(|_| Failure::Preflight)?.ok_or(Failure::Preflight)?;
                let enc = r.try_get::<&str,_>(3).map_err(|_| Failure::Preflight)?.ok_or(Failure::Preflight)?;
                if name != t.database || !enc.eq_ignore_ascii_case("TRUE") || r.try_get::<i32,_>(4).map_err(|_| Failure::Preflight)? != Some(2) || r.try_get::<i32,_>(5).map_err(|_| Failure::Preflight)? != Some(1) { return Err(Failure::Preflight); }
                Ok(Identity { id:r.try_get(1).map_err(|_| Failure::Preflight)?.ok_or(Failure::Preflight)?, lifetime:r.try_get::<&str,_>(2).map_err(|_| Failure::Preflight)?.ok_or(Failure::Preflight)?.to_owned(), database:name.to_owned(), encrypted:enc.eq_ignore_ascii_case("TRUE"), rcsi:Some(true) })
            }
            _ => Err(Failure::Preflight)
        }
    }).await.map_err(|_| Failure::Preflight)?
}
async fn command(db:&Arc<DatabaseRef>, sql:&str, failure:Failure)->Result<u64,Failure>{
    timeout(LIMIT,execute(db,sql,&[])).await.map_err(|_|failure)?.map_err(|_|failure)
}
// Existing mapping AND actual existing private executor/binding. No binding copy.
async fn insert(db:&Arc<DatabaseRef>, engine:Engine, id:i32,label:&str, hook:Option<DriverHook>)->Result<u64,Failure>{
    let p=Probe{id,label:label.into()};
    p.validate().map_err(|_|Failure::Validation)?;
    let (style,expected)=match engine { Engine::Pg=>(PlaceholderStyle::Dollar,"INSERT INTO rquery_tx_probe (id, label) VALUES ($1, $2)"),Engine::Ms=>(PlaceholderStyle::AtP,"INSERT INTO rquery_tx_probe (id, label) VALUES (@P1, @P2)") };
    let (sql,params,identity)=p.build_insert(style);
    if identity || sql!=expected || params!=vec![SqlParam::I32(id),SqlParam::Text(label.into())] {return Err(Failure::Mapping);}
    let n=match hook {
        Some(h)=>DRIVER_HOOK.scope(h,timeout(LIMIT,execute(db,&sql,&params))).await,
        None=>timeout(LIMIT,execute(db,&sql,&params)).await,
    }.map_err(|_|Failure::Uncertain)?.map_err(|_|Failure::Insert)?;
    if n!=1{return Err(Failure::Count);} Ok(n)
}
// Observer uses existing ORM query/mapping. No raw fixture SELECT.
async fn rows(repo:&GenericRepository<Probe>)->Result<Vec<(i32,String)>,Failure>{
    let r=timeout(LIMIT,repo.Select().OrderBy("id").to_list_async()).await.map_err(|_|Failure::Observation)?.map_err(|_|Failure::Observation)?;
    Ok(r.into_iter().map(|p|(p.id,p.label)).collect())
}
// Evidence is populated at operation boundaries, not reconstructed after success.
struct Trace { context: Context, seq: u64, events: Vec<Event> }
impl Trace {
    fn next(&mut self)->u64 { self.seq+=1; self.seq }
    fn event(&mut self, session:&Session, operation:&str, stage:Stage) {
        let seq=self.next(); self.events.push(Event { context:self.context.clone(),session:session.clone(),seq,operation:operation.into(),stage,evidence_ref:format!("local-event-{seq}") });
    }
    fn read(&mut self, session:&Session, phase:ReadPhase, values:Vec<(i32,String)>)->Read {
        let seq=self.next(); let record_id=format!("read-{seq}"); let evidence_ref=format!("local-event-{seq}");
        let r=Read {context:self.context.clone(),session:session.clone(),phase,record_id:record_id.clone(),seq,rows:values.into_iter().map(|(id,label)|Row(id,label)).collect(),evidence_ref:evidence_ref.clone()};
        if phase!=ReadPhase::Baseline { self.events.push(Event{context:self.context.clone(),session:session.clone(),seq,operation:if phase==ReadPhase::Before{"before"}else{"after"}.into(),stage:Stage::ReadAck(record_id),evidence_ref}); }
        r
    }
}
#[derive(Clone, Copy, Debug)]
enum Cleanup { NotStarted, Unconfirmed, RollbackAck, CommitAck }
#[derive(Clone, Copy, Debug)]
enum Phase { Configuration, Gate, AcquireSetup, AcquireWriter, AcquireObserver, PreflightSetup, PreflightWriter, PreflightObserver, FixtureCreate, FixtureInsert, Baseline, Begin, Callback, InsertAdmitted, ExecutorCall, DriverCall, DriverAck, InsertAck, BeforeRead, Commit, Rollback, FinalAck, AfterRead, Oracle }
#[derive(Clone, Copy, Debug)]
enum LocalDisposition { NotAcquired, Unconfirmed, WriterHandleDropped, TransportClosed }
#[derive(Clone, Copy, Debug)]
enum Cause { Failure(Failure), Callback(CallbackError) }
#[derive(Clone, Copy, Debug)]
struct Progress { phase:Phase, primary:Option<Cause>, cleanup:Cleanup, local:LocalDisposition }
#[derive(Clone)]
struct Journal { run:String, state:Arc<std::sync::Mutex<Progress>>, driver_events:Arc<std::sync::Mutex<Vec<(String,Stage)>>> }
#[derive(Debug)]
struct ReportError { run:String, primary:Cause, failure:Failure, phase:Phase, cleanup:Cleanup, local:LocalDisposition, driver_events:Vec<(String,Stage)> }
impl Journal {
    fn new(run:String)->Self { Self{run,state:Arc::new(std::sync::Mutex::new(Progress{phase:Phase::Configuration,primary:None,cleanup:Cleanup::NotStarted,local:LocalDisposition::NotAcquired})),driver_events:Arc::new(std::sync::Mutex::new(vec![]))} }
    fn change(&self,f:impl FnOnce(&mut Progress)){f(&mut self.state.lock().unwrap_or_else(|e|e.into_inner()));}
    fn phase(&self,phase:Phase){self.change(|s|s.phase=phase);}
    fn cause(&self,cause:Cause){self.change(|s|{if s.primary.is_none(){s.primary=Some(cause);}});}
    fn error(&self,failure:Failure)->ReportError {
        self.cause(Cause::Failure(failure));
        let s=*self.state.lock().unwrap_or_else(|e|e.into_inner());
        ReportError{run:self.run.clone(),primary:s.primary.unwrap_or(Cause::Failure(failure)),failure,phase:s.phase,cleanup:s.cleanup,local:s.local,driver_events:self.driver_events.lock().unwrap_or_else(|e|e.into_inner()).clone()}
    }
}
// Scoped to one writer INSERT future; unrelated repository calls see no hook.
struct DriverHook { journal:Journal, operation:String }
tokio::task_local! { static DRIVER_HOOK: DriverHook; }
pub(super) fn driver_boundary(ack:Option<u64>) {
    let _=DRIVER_HOOK.try_with(|h| {
        let (phase,stage)=match ack { None=>(Phase::DriverCall,Stage::DriverCall), Some(n)=>(Phase::DriverAck,Stage::DriverAck(n)) };
        h.journal.phase(phase);
        h.journal.driver_events.lock().unwrap_or_else(|e|e.into_inner()).push((h.operation.clone(),stage));
    });
}
// Only fixed classifications and synthetic correlation identifiers are emitted.
fn run_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("{}-{:?}-{}", std::process::id(), std::time::SystemTime::now(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}
fn report(result: Result<Evidence, ReportError>) {
    match result {
        Ok(e) => {
            eprintln!("run={} terminal={:?} local={:?} remote=unconfirmed events={}",
                e.context.run_case, e.terminal, e.local_closed, e.events.len());
            for event in &e.events {
                eprintln!("run={} seq={} op={} stage={:?}", e.context.run_case,
                    event.seq, event.operation, event.stage);
            }
        }
        Err(e) => { for (op,stage) in &e.driver_events { eprintln!("run={} op={} stage={:?}",e.run,op,stage); } panic!("TX001 run={} primary={:?} failure={:?} phase={:?} finalization={:?} local={:?} remote=unconfirmed",
            e.run, e.primary, e.failure, e.phase, e.cleanup, e.local) },
    }
}
fn session(i:&Identity)->Session {Session{id:i.id.to_string(),lifetime:i.lifetime.clone()}}
// A successful strict handshake is not an independent audit of driver TLS semantics.
// Fail closed until CT-G01 verifies the pinned drivers and ordinary-role metadata.
const TLS_AND_METADATA_REVIEWED:bool=false;
async fn run(engine:Engine,case:Case)->Result<Evidence,ReportError>{
    let journal=Journal::new(format!("{:?}-{:?}-{}",engine,case,run_id()));
    let t=target(engine,case).map_err(|f|journal.error(f))?;
    journal.phase(Phase::Gate);
    if !TLS_AND_METADATA_REVIEWED {return Err(journal.error(Failure::Preflight));}
    let owner=journal.clone();
    tokio::spawn(async move {
        // Journal outlives the cancelled future; no remote outcome inferred.
        timeout(Duration::from_secs(120),run_owned(t,case,&owner)).await
            .map_err(|_|owner.error(Failure::Deadline))?
    }).await.map_err(|_|journal.error(Failure::Owner))?
}
async fn run_owned(t:Target,case:Case,journal:&Journal)->Result<Evidence,ReportError>{
    let early=|f|journal.error(f);
    let engine=t.engine;
    journal.change(|s|{s.phase=Phase::AcquireSetup;s.local=LocalDisposition::Unconfirmed;});
    let (setup,_setup_transport)=acquire(&t).await.map_err(early)?;
    journal.phase(Phase::AcquireWriter); let (writer,writer_transport)=acquire(&t).await.map_err(early)?;
    journal.phase(Phase::AcquireObserver); let (observer,_observer_transport)=acquire(&t).await.map_err(early)?;
    journal.phase(Phase::PreflightSetup); let ia=preflight(&setup,&t).await.map_err(early)?; journal.phase(Phase::PreflightWriter); let ib=preflight(&writer,&t).await.map_err(early)?; journal.phase(Phase::PreflightObserver); let ic=preflight(&observer,&t).await.map_err(early)?; let a=session(&ia); let b=session(&ib); let c=session(&ic);
    if a.id==b.id || a.id==c.id || b.id==c.id || a.lifetime.is_empty() || b.lifetime.is_empty() || c.lifetime.is_empty(){return Err(early(Failure::Preflight));}
    let context=Context{run_case:journal.run.clone(),engine:match engine{Engine::Pg=>oracle::Engine::PostgreSql,Engine::Ms=>oracle::Engine::SqlServer},case:match case{Case::Commit=>oracle::Case::Commit,Case::RollbackCallback=>oracle::Case::RollbackCallback}};
    let mut trace=Trace{context:context.clone(),seq:0,events:vec![]};
    let mut preflights=vec![];
    for (sess, observed) in [(&a,&ia),(&b,&ib),(&c,&ic)] {let seq=trace.next(); preflights.push(Preflight{context:context.clone(),session:sess.clone(),seq,expected_database:t.database.clone(),observed_database:observed.database.clone(),trust_chain_verified:true,server_name_verified:true,encrypted:observed.encrypted,isolation:Isolation::ReadCommitted,rcsi:observed.rcsi,evidence_ref:format!("local-preflight-{seq}")});}
    // CREATE without IF NOT EXISTS: a prior fixture rejects reuse; never drop/reset.
    journal.phase(Phase::FixtureCreate);
    command(&setup,"CREATE TABLE rquery_tx_probe (id INTEGER NOT NULL PRIMARY KEY, label VARCHAR(64) NOT NULL)",Failure::Fixture).await.map_err(early)?;
    journal.phase(Phase::FixtureInsert);
    insert(&setup,engine,1,"baseline",None).await.map_err(early)?;
    let repo=GenericRepository::<Probe>::new(Arc::try_unwrap(observer).map_err(|_|early(Failure::Owner))?);
    journal.phase(Phase::Baseline);
    let baseline=trace.read(&c,ReadPhase::Baseline,rows(&repo).await.map_err(early)?);
    if baseline.rows!=oracle::baseline(){return Err(early(Failure::Observation));}
    journal.change(|s|{s.phase=Phase::Begin;s.cleanup=Cleanup::Unconfirmed;});
    trace.event(&b,"begin",Stage::BeginDispatch);
    command(&writer,if engine==Engine::Pg{"BEGIN"}else{"BEGIN TRANSACTION"},Failure::BeginUnknown).await.map_err(early)?;
    trace.event(&b,"begin",Stage::BeginAck);trace.event(&b,"callback",Stage::CallbackStart);
    journal.phase(Phase::Callback);
    let mut captured=None;
    let outcome=async {
        for (i,Row(id,label)) in oracle::inserts(context.case).into_iter().enumerate(){
            journal.phase(Phase::InsertAdmitted); let op=format!("insert-{}",i+1);trace.event(&b,&op,Stage::Admit);
            let n=insert(&writer,engine,id,&label,Some(DriverHook{journal:journal.clone(),operation:op.clone()})).await.map_err(CallbackError::Scoped)?;
            let observed=journal.driver_events.lock().unwrap_or_else(|e|e.into_inner()).iter().filter(|(name,_)|name==&op).map(|(_,stage)|stage.clone()).collect::<Vec<_>>();
            if observed!=vec![Stage::DriverCall,Stage::DriverAck(n)] {return Err(CallbackError::Scoped(Failure::Oracle));}
            for stage in observed {trace.event(&b,&op,stage);}
            journal.phase(Phase::InsertAck); trace.event(&b,&op,Stage::InsertAck(n));
        }
        journal.phase(Phase::BeforeRead);
        let before=trace.read(&c,ReadPhase::Before,rows(&repo).await.map_err(CallbackError::Scoped)?);
        if before.rows!=oracle::baseline(){return Err(CallbackError::Scoped(Failure::Observation));}
        captured=Some(before);
        if case==Case::Commit{Ok(())}else{Err(CallbackError::Deliberate)}
    }.await;
    let terminal=match outcome {
        Ok(())=>{journal.phase(Phase::Commit);trace.event(&b,"callback",Stage::CallbackOk);trace.event(&b,"commit",Stage::CommitHandoff);command(&writer,"COMMIT",Failure::CommitUnknown).await.map_err(early)?;journal.change(|s|{s.cleanup=Cleanup::CommitAck;s.phase=Phase::FinalAck;});trace.event(&b,"commit",Stage::CommitAck);Terminal::Committed},
        Err(CallbackError::Deliberate)=>{journal.cause(Cause::Callback(CallbackError::Deliberate));journal.phase(Phase::Rollback);trace.event(&b,"callback",Stage::CallbackErr(oracle::CallbackError::Deliberate));trace.event(&b,"rollback",Stage::RollbackHandoff);command(&writer,"ROLLBACK",Failure::RollbackUnknown).await.map_err(early)?;journal.change(|s|{s.cleanup=Cleanup::RollbackAck;s.phase=Phase::FinalAck;});trace.event(&b,"rollback",Stage::RollbackAck);Terminal::RolledBackCallback(oracle::CallbackError::Deliberate)},
        // Unexpected failure leaves remote outcome and local closure unconfirmed.
        // No rollback acknowledgement is manufactured after uncertain dispatch.
        Err(CallbackError::Scoped(f))=>{journal.cause(Cause::Callback(CallbackError::Scoped(f)));return Err(journal.error(f));},
    };
    // Require exclusive ownership before dropping the native client.
    let native=Arc::try_unwrap(writer).map_err(|_|early(Failure::LocalClosure))?;
    match (native,writer_transport) {
        (DatabaseRef::Postgres(client),Some(mut transport))=>{
            drop(Arc::try_unwrap(client).map_err(|_|early(Failure::LocalClosure))?);
            journal.change(|s|s.local=LocalDisposition::WriterHandleDropped);
            match timeout(LIMIT,&mut transport).await {
                Ok(Ok(Ok(())))=>{},
                _=>{transport.abort(); return Err(early(Failure::LocalClosure));}
            }
        },
        (DatabaseRef::Mssql(client),None)=>{
            drop(Arc::try_unwrap(client).map_err(|_|early(Failure::LocalClosure))?.into_inner());
        },
        _=>return Err(early(Failure::LocalClosure)),
    }
    journal.change(|s|s.local=LocalDisposition::TransportClosed);
    journal.phase(Phase::AfterRead);
    let before=captured.ok_or_else(||journal.error(Failure::Observation))?;
    let after=trace.read(&c,ReadPhase::After,rows(&repo).await.map_err(early)?);
    let evidence=Evidence{context,setup:a,writer:b,observer:c,preflight:preflights,baseline,before,after,events:trace.events,terminal,local_closed:true,remote:Remote::Unconfirmed};
    journal.phase(Phase::Oracle);
    oracle::verify(&evidence).map_err(|_|journal.error(Failure::Oracle))?;
    Ok(evidence)
}
#[tokio::test] #[ignore = "isolated candidate; owner execution gate required"]
async fn tx001_pg_commit(){report(run(Engine::Pg,Case::Commit).await);}
#[tokio::test] #[ignore = "isolated candidate; owner execution gate required"]
async fn tx001_pg_rollback_callback(){report(run(Engine::Pg,Case::RollbackCallback).await);}
#[tokio::test] #[ignore = "isolated candidate; owner execution gate required"]
async fn tx001_ms_commit(){report(run(Engine::Ms,Case::Commit).await);}
#[tokio::test] #[ignore = "isolated candidate; owner execution gate required"]
async fn tx001_ms_rollback_callback(){report(run(Engine::Ms,Case::RollbackCallback).await);}
