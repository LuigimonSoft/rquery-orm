//! Generic test-only oracle. No concrete adapter, no simulated engine.
#![allow(dead_code)]
use std::{future::Future, pin::Pin, sync::{Arc, Mutex}, time::Duration};
pub type Fut<'a,T> = Pin<Box<dyn Future<Output=T> + Send + 'a>>;
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Engine { PostgreSql, SqlServer }
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Case { Commit, RollbackCallback }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Row(pub i32,pub String);
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum CallbackError { Deliberate, InsertFailed, ObservationFailed }
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Terminal { Committed, RolledBackCallback(CallbackError), Other }
// Internal classification only; no public error variant or TASS ID.
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum NativeClass { Duplicate, Other }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Session { pub id:String, pub lifetime:String }
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Isolation { ReadCommitted }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Context { pub run_case:String, pub engine:Engine, pub case:Case }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Preflight {
    pub context:Context, pub session:Session, pub seq:u64,
    pub expected_database:String, pub observed_database:String,
    pub trust_chain_verified:bool, pub server_name_verified:bool, pub encrypted:bool,
    pub isolation:Isolation, pub rcsi:Option<bool>, pub evidence_ref:String,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum ReadPhase { Baseline, Before, After }
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Read {
    pub context:Context, pub session:Session, pub phase:ReadPhase,
    pub record_id:String, pub seq:u64, pub rows:Vec<Row>, pub evidence_ref:String,
}
#[derive(Clone,Debug,PartialEq,Eq)] pub enum Stage {
    BeginDispatch, BeginAck, CallbackStart, Admit, ExecutorCall, Dispatch, DriverCall, DriverAck(u64), InsertAck(u64),
    ReadAck(String), CallbackOk, CallbackErr(CallbackError), CommitHandoff, CommitAck,
    RollbackHandoff, RollbackAck,
}
#[derive(Clone,Debug,PartialEq,Eq)] pub struct Event {
    pub context:Context, pub session:Session, pub seq:u64, pub operation:String,
    pub stage:Stage, pub evidence_ref:String,
}
#[derive(Clone,Debug,PartialEq,Eq)] pub enum Remote { ObservedRetired { original:Session, evidence_ref:String }, Unconfirmed }
#[derive(Clone,Debug)] pub struct Evidence {
    pub context:Context, pub setup:Session, pub writer:Session, pub observer:Session,
    pub preflight:Vec<Preflight>, pub baseline:Read, pub before:Read, pub after:Read,
    pub events:Vec<Event>, pub terminal:Terminal, pub local_closed:bool, pub remote:Remote,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub enum Failure { Identity, Preflight, Rows, Events, Terminal, LocalClosure, Adapter, Deadline }
#[derive(Clone,Copy,Debug)] pub struct Limits { pub operation:Duration, pub cleanup:Duration }
fn row(id:i32,s:&str)->Row { Row(id,s.into()) }
pub fn baseline()->Vec<Row>{vec![row(1,"baseline")]}
pub fn inserts(case:Case)->Vec<Row>{match case {Case::Commit=>vec![row(10,"first"),row(11,"second")],Case::RollbackCallback=>vec![row(20,"rollback")]}}
// Concrete implementation must use ORM mapping and actual scoped ORM execution.
// All operations require bounded deadlines; owner must settle independently of caller.
pub trait Scope: Send { fn insert<'a>(&'a mut self,row:&'a Row)->Fut<'a,Result<(),Failure>>; }
pub trait Observer: Send { fn read_before<'a>(&'a mut self)->Fut<'a,Result<Read,Failure>>; }
pub trait Adapter: Send {
    fn prepare<'a>(&'a mut self,context:&'a Context,limits:Limits)->Fut<'a,Result<(),Failure>>;
    fn transaction<'a,F>(&'a mut self,callback:F)->Fut<'a,Result<Terminal,Failure>>
    where F:for<'tx> FnOnce(&'tx mut (dyn Scope+'tx), &'tx mut (dyn Observer+'tx))->Fut<'tx,Result<(),CallbackError>>+Send+'a;
    fn collect<'a>(&'a mut self,terminal:Terminal)->Fut<'a,Result<Evidence,Failure>>;
    // Must settle/close even after prepare/transaction/collect errors. No retry.
    fn settle<'a>(&'a mut self,deadline:Duration)->Fut<'a,Result<(),Failure>>;
}
// The callback stores its actual observation outside the adapter's report.
// The adapter cannot replace this record with a later read without detection.
pub async fn run<A:Adapter>(a:&mut A,context:Context,limits:Limits)->Result<Evidence,Failure>{
    if context.run_case.is_empty() || limits.operation.is_zero() || limits.cleanup.is_zero(){return Err(Failure::Adapter);}
    let result=run_inner(a,context,limits).await;
    let cleanup=a.settle(limits.cleanup).await;
    match (result,cleanup) { (Ok(e),Ok(()))=>Ok(e), (Err(e),Ok(()))=>Err(e), (_,Err(e))=>Err(e) }
}
async fn run_inner<A:Adapter>(a:&mut A,context:Context,limits:Limits)->Result<Evidence,Failure>{
    a.prepare(&context,limits).await?;
    let captured=Arc::new(Mutex::new(None::<Read>));
    let slot=Arc::clone(&captured); let case=context.case; let callback_context=context.clone();
    let terminal=a.transaction(move |scope,observer| Box::pin(async move {
        for r in inserts(case) { scope.insert(&r).await.map_err(|_|CallbackError::InsertFailed)?; }
        let before=observer.read_before().await.map_err(|_|CallbackError::ObservationFailed)?;
        if before.context!=callback_context || before.phase!=ReadPhase::Before || before.rows!=baseline(){return Err(CallbackError::ObservationFailed);}
        *slot.lock().map_err(|_|CallbackError::ObservationFailed)?=Some(before);
        match case {Case::Commit=>Ok(()),Case::RollbackCallback=>Err(CallbackError::Deliberate)}
    })).await?;
    let e=a.collect(terminal).await?;
    let actual=captured.lock().map_err(|_|Failure::Adapter)?.take().ok_or(Failure::Rows)?;
    if e.context!=context || e.terminal!=terminal || e.before!=actual{return Err(Failure::Adapter);}
    verify(&e)?; Ok(e)
}
pub fn verify(e:&Evidence)->Result<(),Failure>{
    let sessions=[&e.setup,&e.writer,&e.observer];
    if sessions.iter().any(|s|s.id.is_empty()||s.lifetime.is_empty()) || e.setup.id==e.writer.id || e.setup.id==e.observer.id || e.writer.id==e.observer.id{return Err(Failure::Identity);}
    let begin=e.events.first().ok_or(Failure::Events)?.seq;
    if e.preflight.len()!=3{return Err(Failure::Preflight);}
    let database=&e.preflight[0].expected_database;
    for session in sessions {
        let mut found=e.preflight.iter().filter(|p| &p.session==session);
        let p=found.next().ok_or(Failure::Preflight)?;
        if found.next().is_some() || p.context!=e.context || p.seq>=begin || database.is_empty() || &p.expected_database!=database || &p.observed_database!=database || !p.trust_chain_verified || !p.server_name_verified || !p.encrypted || p.evidence_ref.is_empty() || p.isolation!=Isolation::ReadCommitted || (e.context.engine==Engine::SqlServer && p.rcsi!=Some(true)) || (e.context.engine==Engine::PostgreSql && p.rcsi.is_some()){return Err(Failure::Preflight);}
    }
    let reads=[(&e.baseline,ReadPhase::Baseline),(&e.before,ReadPhase::Before),(&e.after,ReadPhase::After)];
    for (r,phase) in reads {if r.context!=e.context || r.session!=e.observer || r.phase!=phase || r.record_id.is_empty() || r.evidence_ref.is_empty(){return Err(Failure::Rows);}}
    if e.baseline.record_id==e.before.record_id || e.baseline.record_id==e.after.record_id || e.before.record_id==e.after.record_id || e.baseline.seq>=begin || e.preflight.iter().any(|p|p.seq>=e.baseline.seq){return Err(Failure::Events);}
    let mut expected=baseline(); if e.context.case==Case::Commit{expected.extend(inserts(e.context.case));}
    if e.baseline.rows!=baseline()||e.before.rows!=baseline()||e.after.rows!=expected{return Err(Failure::Rows);}
    let mut stages=vec![("begin",Stage::BeginDispatch),("begin",Stage::BeginAck),("callback",Stage::CallbackStart),("insert-1",Stage::Admit),("insert-1",Stage::DriverCall),("insert-1",Stage::DriverAck(1)),("insert-1",Stage::InsertAck(1))];
    if e.context.case==Case::Commit{stages.extend([("insert-2",Stage::Admit),("insert-2",Stage::DriverCall),("insert-2",Stage::DriverAck(1)),("insert-2",Stage::InsertAck(1))]);}
    stages.push(("before",Stage::ReadAck(e.before.record_id.clone())));
    match e.context.case {Case::Commit=>{if e.terminal!=Terminal::Committed{return Err(Failure::Terminal);} stages.extend([("callback",Stage::CallbackOk),("commit",Stage::CommitHandoff),("commit",Stage::CommitAck)]);},Case::RollbackCallback=>{if e.terminal!=Terminal::RolledBackCallback(CallbackError::Deliberate){return Err(Failure::Terminal);} stages.extend([("callback",Stage::CallbackErr(CallbackError::Deliberate)),("rollback",Stage::RollbackHandoff),("rollback",Stage::RollbackAck)]);}}
    stages.push(("after",Stage::ReadAck(e.after.record_id.clone())));
    if e.events.len()!=stages.len() || e.events.windows(2).any(|w|w[0].seq>=w[1].seq){return Err(Failure::Events);}
    for (event,(op,stage)) in e.events.iter().zip(stages) {
        let read=match op {"before"=>Some(&e.before),"after"=>Some(&e.after),_=>None};
        let session=read.map(|r|&r.session).unwrap_or(&e.writer);
        if event.context!=e.context || &event.session!=session || event.operation!=op || event.stage!=stage || event.evidence_ref.is_empty(){return Err(Failure::Events);}
        if let Some(r)=read {if event.seq!=r.seq || event.evidence_ref!=r.evidence_ref{return Err(Failure::Events);}}
    }
    if !e.local_closed{return Err(Failure::LocalClosure);}
    if let Remote::ObservedRetired{original,evidence_ref}=&e.remote {if original!=&e.writer || evidence_ref.is_empty(){return Err(Failure::Identity);}}
    Ok(())
}
