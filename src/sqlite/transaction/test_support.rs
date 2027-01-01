//! Per-connection test-only worker gates and fault injection.
use super::SqliteTransactionError;
use rusqlite::{Connection, ErrorCode};
use crate::{Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqliteBatchError, SqliteConnection, SqliteInsertError};
use std::{
    collections::HashMap,
    future::Future,
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex as StdMutex},
    time::Duration,
};
use tokio::sync::{oneshot, Semaphore};

const DEADLINE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(in crate::sqlite) enum Phase {
    Begin,
    Insert,
    OrdinaryInsert,
    Commit,
    FinishError,
    Rollback,
}

struct WorkerGate {
    entered: oneshot::Sender<()>,
    release: mpsc::Receiver<()>,
}

struct Gate {
    entered: oneshot::Receiver<()>,
    release: mpsc::Sender<()>,
}

impl Gate {
    async fn wait(&mut self) {
        bounded(&mut self.entered).await.expect("worker must enter gate");
    }

    fn release(self) {
        self.release.send(()).expect("worker still waiting");
    }
}

pub(in crate::sqlite) struct Hooks {
    gates: StdMutex<HashMap<Phase, WorkerGate>>,
    pub(super) permits: Arc<Semaphore>,
    commit_requested: AtomicBool,
    fail_rollback: AtomicBool,
}

impl Hooks {
    pub(in crate::sqlite) fn new() -> Self {
        Self {
            gates: StdMutex::new(HashMap::new()),
            permits: Arc::new(Semaphore::new(super::super::MAX_BLOCKING_JOBS)),
            commit_requested: AtomicBool::new(false),
            fail_rollback: AtomicBool::new(false),
        }
    }

    fn gate(&self, phase: Phase) -> Gate {
        let (entered, entered_rx) = oneshot::channel();
        let (release, release_rx) = mpsc::channel();
        assert!(self.gates.lock().unwrap().insert(phase, WorkerGate { entered, release: release_rx }).is_none());
        Gate { entered: entered_rx, release }
    }

    pub(super) fn requested(&self, phase: Phase) {
        if phase == Phase::Commit {
            self.commit_requested.store(true, Ordering::SeqCst);
        }
    }

    pub(in crate::sqlite) fn pause(&self, phase: Phase) {
        let gate = self.gates.lock().unwrap().remove(&phase);
        if let Some(gate) = gate {
            gate.entered.send(()).expect("test waiting for worker");
            gate.release.recv_timeout(DEADLINE).expect("test must release worker");
        }
    }

    pub(super) fn rollback(&self, connection: &Connection) -> rusqlite::Result<()> {
        assert!(!connection.is_autocommit(), "fault requires a real active transaction");
        if self.fail_rollback.load(Ordering::SeqCst) {
            // Inject a driver-shaped failure exactly at the native ROLLBACK
            // boundary, leaving the transaction active for the real discard path.
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_AUTH),
                Some("private rollback SQL/value fixture".into()),
            ));
        }
        connection.execute_batch("ROLLBACK")
    }
}

async fn bounded<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(DEADLINE, future).await.expect("test synchronization timed out")
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "BoundaryParents", sqlite)]
struct Parent {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity)]
#[table(name = "BoundaryChildren", sqlite)]
struct Child {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "ParentId")]
    parent_id: i32,
}

fn parent(id: i32) -> Parent {
    Parent { id, name: format!("Parent {id}") }
}

struct Fixture {
    path: PathBuf,
    conn: Arc<SqliteConnection>,
}

impl Fixture {
    fn create_database_path() -> std::io::Result<PathBuf> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rquery-tx-boundary-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&dir)?;
        Ok(dir.join("database.sqlite"))
    }

    async fn new(deferred: bool) -> Self {
        let path = tokio::task::spawn_blocking(Self::create_database_path)
            .await
            .expect("fixture directory worker failed")
            .expect("failed to create SQLite fixture directory");
        let conn = Arc::new(bounded(SqliteConnection::open(&path)).await.unwrap());
        let fk = if deferred { " DEFERRABLE INITIALLY DEFERRED" } else { "" };
        bounded(conn.execute_batch(&format!(
            "CREATE TABLE BoundaryParents (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL);
             CREATE TABLE BoundaryChildren (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES BoundaryParents(Id){fk});"
        ))).await.unwrap();
        bounded(Self::repo(&conn).insert_async(&parent(50))).await.unwrap();
        Self { path, conn }
    }

    fn repo(conn: &Arc<SqliteConnection>) -> GenericRepository<Parent> {
        GenericRepository::new(DatabaseRef::Sqlite(conn.clone()))
    }

    async fn ids(conn: &Arc<SqliteConnection>) -> Vec<i32> {
        Self::repo(conn).Select().OrderBy("BoundaryParents.Id").to_list_async().await
            .unwrap().into_iter().map(|row| row.id).collect()
    }

    async fn reopen(&self, expected: &[i32]) {
        bounded(self.conn.close()).await.unwrap();
        let reopened = Arc::new(bounded(SqliteConnection::open(&self.path)).await.unwrap());
        assert_eq!(bounded(Self::ids(&reopened)).await, expected);
        let children = GenericRepository::<Child>::new(DatabaseRef::Sqlite(reopened.clone()));
        assert!(bounded(children.Select().to_list_async()).await.unwrap().is_empty());
        bounded(reopened.close()).await.unwrap();
    }

    async fn reuse(&self, id: i32) {
        bounded(Self::repo(&self.conn).insert_async(&parent(id))).await.unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.path.parent().unwrap());
    }
}

#[derive(Debug, thiserror::Error)]
#[error("custom callback failure")]
struct CallbackFailure;

fn assert_unusable(error: anyhow::Error) {
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)), "{error:?}");
}

#[derive(Clone, Copy)]
enum PrimaryFailure {
    ImmediateForeignKey,
    Custom,
    DeferredForeignKey,
}

async fn dual_failure(primary: PrimaryFailure) {
    let fixture = Fixture::new(matches!(primary, PrimaryFailure::DeferredForeignKey)).await;
    fixture.conn.transaction_hooks.fail_rollback.store(true, Ordering::SeqCst);
    let mut cleanup = fixture.conn.transaction_hooks.gate(Phase::Rollback);
    let conn = fixture.conn.clone();
    let task = tokio::spawn(async move {
        conn.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            if matches!(primary, PrimaryFailure::Custom) {
                return Err(CallbackFailure.into());
            }
            tx.repository::<Child>().insert_async(&Child { id: 1, parent_id: 999 }).await?;
            Ok(())
        })).await
    });
    cleanup.wait().await;

    // These futures are polled while the native rollback is deliberately
    // paused, not merely after a task was spawned.
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut write = Box::pin(repo.insert_async(&value));
    let query = repo.Select();
    let mut read = Box::pin(query.to_list_async());
    let mut batch = Box::pin(fixture.conn.execute_batch("INSERT INTO BoundaryParents VALUES (3, 'batch')"));
    let mut close = Box::pin(fixture.conn.close());
    assert!(futures::poll!(&mut write).is_pending());
    assert!(futures::poll!(&mut read).is_pending());
    assert!(futures::poll!(&mut batch).is_pending());
    assert!(futures::poll!(&mut close).is_pending());
    cleanup.release();

    let error = bounded(task).await.unwrap().unwrap_err();
    assert!(!format!("{error:?}").contains("private rollback SQL/value fixture"));
    let mut immediate_disposition = None;
    match error.downcast_ref::<SqliteTransactionError>() {
        Some(SqliteTransactionError::Cleanup { code: Some(ErrorCode::AuthorizationForStatementDenied), primary: source }) => {
            match primary {
                PrimaryFailure::ImmediateForeignKey => {
                    immediate_disposition = Some(match (source.downcast_ref::<SqliteInsertError>(), source.to_string().as_str(), source.chain().count(), error.chain().count()) {
                        (Some(SqliteInsertError::ConstraintViolation), "SQLite INSERT constraint violation", 1, 2) => "EXPECTED_CONSTRAINT",
                        (Some(SqliteInsertError::Execute), "SQLite INSERT execution failed", 1, 2) => "HISTORICAL_EXECUTE",
                        _ => "UNCLASSIFIED",
                    });
                }
                PrimaryFailure::Custom => assert!(source.downcast_ref::<CallbackFailure>().is_some()),
                PrimaryFailure::DeferredForeignKey => assert!(matches!(source.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Commit(Some(ErrorCode::ConstraintViolation))))),
            }
        }
        other => panic!("expected both primary and cleanup failures, got {other:?}"),
    }
    assert_unusable(bounded(write).await.unwrap_err());
    assert_unusable(bounded(read).await.unwrap_err());
    assert_unusable(bounded(batch).await.unwrap_err());
    bounded(close).await.unwrap(); // close remains idempotent
    assert_unusable(bounded(repo.insert_async(&parent(4))).await.unwrap_err());
    fixture.reopen(&[50]).await;
    if let Some(disposition) = immediate_disposition {
        eprintln!("ERR-02 F06_CLEANUP_FK {disposition} STATE_WAITERS_DISCARD_REOPEN_VERIFIED");
        assert_eq!(disposition, "EXPECTED_CONSTRAINT", "ERR-02 F06 expected scoped primary constraint category");
    }
}

#[tokio::test]
async fn callback_fk_and_rollback_failure_discard_before_waiters() {
    dual_failure(PrimaryFailure::ImmediateForeignKey).await;
}

#[tokio::test]
async fn custom_callback_and_rollback_failure_preserve_both_causes() {
    dual_failure(PrimaryFailure::Custom).await;
}

#[tokio::test]
async fn commit_and_rollback_failure_preserve_both_causes() {
    dual_failure(PrimaryFailure::DeferredForeignKey).await;
}

#[tokio::test]
async fn cancel_while_waiting_for_admission_never_starts_callback() {
    let fixture = Fixture::new(false).await;
    let guard = fixture.conn.inner.clone().lock_owned().await;
    let mut transaction = Box::pin(fixture.conn.transaction(|_| Box::pin(async {
        panic!("cancelled admission must not invoke callback");
        #[allow(unreachable_code)]
        Ok::<(), anyhow::Error>(())
    })));
    assert!(futures::poll!(&mut transaction).is_pending());
    drop(transaction);
    drop(guard);
    fixture.reuse(2).await;
    fixture.reopen(&[2, 50]).await;
}

#[tokio::test]
async fn cancel_after_begin_dispatch_drains_before_cleanup() {
    let fixture = Fixture::new(false).await;
    let mut begin = fixture.conn.transaction_hooks.gate(Phase::Begin);
    let mut cleanup = fixture.conn.transaction_hooks.gate(Phase::Rollback);
    let conn = fixture.conn.clone();
    let task = tokio::spawn(async move {
        conn.transaction(|_| Box::pin(async {
            panic!("cancelled BEGIN must not invoke callback");
            #[allow(unreachable_code)]
            Ok::<(), anyhow::Error>(())
        })).await
    });
    begin.wait().await;
    task.abort();
    assert!(bounded(task).await.unwrap_err().is_cancelled());
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut writer = Box::pin(repo.insert_async(&value));
    assert!(futures::poll!(&mut writer).is_pending());
    begin.release();
    cleanup.wait().await;
    assert!(futures::poll!(&mut writer).is_pending());
    cleanup.release();
    bounded(writer).await.unwrap();
    fixture.reopen(&[2, 50]).await;
}

#[tokio::test]
async fn cancel_after_insert_dispatch_holds_reservation_through_rollback() {
    let fixture = Fixture::new(false).await;
    let mut insert = fixture.conn.transaction_hooks.gate(Phase::Insert);
    let mut cleanup = fixture.conn.transaction_hooks.gate(Phase::Rollback);
    let conn = fixture.conn.clone();
    let task = tokio::spawn(async move {
        conn.transaction(|tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            Ok(())
        })).await
    });
    insert.wait().await;
    task.abort();
    assert!(bounded(task).await.unwrap_err().is_cancelled());
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut write = Box::pin(repo.insert_async(&value));
    let mut read = Box::pin(Fixture::ids(&fixture.conn));
    let mut batch = Box::pin(fixture.conn.execute_batch("INSERT INTO BoundaryParents VALUES (3, 'batch')"));
    let mut close = Box::pin(fixture.conn.close());
    assert!(futures::poll!(&mut write).is_pending());
    assert!(futures::poll!(&mut read).is_pending());
    assert!(futures::poll!(&mut batch).is_pending());
    assert!(futures::poll!(&mut close).is_pending());
    insert.release();
    cleanup.wait().await;
    assert!(futures::poll!(&mut write).is_pending());
    assert!(futures::poll!(&mut read).is_pending());
    assert!(futures::poll!(&mut batch).is_pending());
    assert!(futures::poll!(&mut close).is_pending());
    cleanup.release();
    bounded(write).await.unwrap();
    assert_eq!(bounded(read).await, vec![2, 50]);
    bounded(batch).await.unwrap();
    bounded(close).await.unwrap();
    fixture.reopen(&[2, 3, 50]).await;
}

#[tokio::test]
async fn dropped_scoped_insert_drains_before_next_insert_and_commit() {
    let fixture = Fixture::new(false).await;
    let mut gate = fixture.conn.transaction_hooks.gate(Phase::Insert);
    bounded(fixture.conn.transaction(move |tx| Box::pin(async move {
        let repo = tx.repository::<Parent>();
        let value = parent(1);
        let mut first = Box::pin(repo.insert_async(&value));
        tokio::select! {
            _ = gate.wait() => {},
            result = &mut first => panic!("first INSERT completed before gate: {result:?}"),
        }
        drop(first);
        let value = parent(2);
        let mut second = Box::pin(repo.insert_async(&value));
        assert!(futures::poll!(&mut second).is_pending());
        gate.release();
        bounded(second).await?;
        Ok(())
    }))).await.unwrap();
    fixture.reuse(3).await;
    fixture.reopen(&[1, 2, 3, 50]).await;
}

#[tokio::test]
async fn dropped_scoped_insert_drains_before_commit_without_another_write() {
    let fixture = Fixture::new(false).await;
    let mut gate = fixture.conn.transaction_hooks.gate(Phase::Insert);
    let (done_tx, mut done_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let conn = fixture.conn.clone();
    let mut task = Box::pin(conn.transaction(move |tx| Box::pin(async move {
        let repo = tx.repository::<Parent>();
        let value = parent(1);
        let mut first = Box::pin(repo.insert_async(&value));
        tokio::select! {
            _ = gate.wait() => {},
            result = &mut first => panic!("first INSERT completed before gate: {result:?}"),
        }
        drop(first);
        done_tx.send(gate).unwrap_or_else(|_| panic!("test receiver dropped"));
        release_rx.await?;
        Ok(())
    })));
    let gate = tokio::select! {
        gate = &mut done_rx => gate.unwrap(),
        result = &mut task => panic!("transaction completed before gate: {result:?}"),
    };
    release_tx.send(()).unwrap();
    assert!(futures::poll!(&mut task).is_pending(), "COMMIT must drain dispatched INSERT");
    gate.release();
    bounded(task).await.unwrap();
    fixture.reuse(2).await;
    fixture.reopen(&[1, 2, 50]).await;
}

#[tokio::test]
async fn cancel_waiting_for_commit_permit_rolls_back_without_dispatch() {
    let fixture = Fixture::new(false).await;
    let (ready_tx, mut ready_rx) = oneshot::channel();
    let (finish_tx, finish_rx) = oneshot::channel();
    let mut cleanup = fixture.conn.transaction_hooks.gate(Phase::Rollback);
    let mut commit = Box::pin(fixture.conn.transaction(move |tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(1)).await?;
        ready_tx.send(()).unwrap();
        finish_rx.await?;
        Ok(())
    })));
    tokio::select! {
        result = &mut ready_rx => result.unwrap(),
        result = &mut commit => panic!("transaction completed before callback release: {result:?}"),
    }
    let all = bounded(fixture.conn.transaction_hooks.permits.clone()
        .acquire_many_owned(super::super::MAX_BLOCKING_JOBS as u32)).await.unwrap();
    finish_tx.send(()).unwrap();
    assert!(futures::poll!(&mut commit).is_pending());
    assert!(fixture.conn.transaction_hooks.commit_requested.load(Ordering::SeqCst),
        "callback must have reached actual COMMIT permit acquisition");
    drop(commit);
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut writer = Box::pin(repo.insert_async(&value));
    assert!(futures::poll!(&mut writer).is_pending());
    drop(all);
    cleanup.wait().await; // confirms COMMIT was not dispatched
    assert!(futures::poll!(&mut writer).is_pending());
    cleanup.release();
    bounded(writer).await.unwrap();
    fixture.reopen(&[2, 50]).await;
}

#[tokio::test]
async fn cancel_after_commit_dispatch_does_not_claim_rollback() {
    let fixture = Fixture::new(false).await;
    let mut commit = fixture.conn.transaction_hooks.gate(Phase::Commit);
    let conn = fixture.conn.clone();
    let task = tokio::spawn(async move {
        conn.transaction(|tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            Ok(())
        })).await
    });
    commit.wait().await;
    task.abort();
    assert!(bounded(task).await.unwrap_err().is_cancelled());
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut writer = Box::pin(repo.insert_async(&value));
    assert!(futures::poll!(&mut writer).is_pending());
    commit.release();
    bounded(writer).await.unwrap();
    fixture.reopen(&[1, 2, 50]).await;
}

// Dedicated ordinary-write fixture: never remove an unsettled database.
struct OrdinaryFixture {
    path: PathBuf,
    conn: Arc<SqliteConnection>,
    cleanup_armed: bool,
}

impl OrdinaryFixture {
    async fn new() -> Self {
        // A timed-out directory worker may leave an isolated path; do not force cleanup.
        let path = bounded(tokio::task::spawn_blocking(Fixture::create_database_path))
            .await.expect("ordinary fixture directory worker failed")
            .expect("failed to create ordinary fixture directory");
        let conn = Arc::new(bounded(SqliteConnection::open(&path)).await.unwrap());
        let fixture = Self { path, conn, cleanup_armed: false };
        bounded(fixture.conn.execute_batch(
            "CREATE TABLE BoundaryParents (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL);
             CREATE TABLE BoundaryChildren (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES BoundaryParents(Id));"
        )).await.unwrap();
        bounded(Fixture::repo(&fixture.conn).insert_async(&parent(50))).await.unwrap();
        fixture
    }

    async fn assert_rows(conn: &Arc<SqliteConnection>, expected: &[i32]) {
        let rows = bounded(Fixture::repo(conn).Select().OrderBy("BoundaryParents.Id").to_list_async()).await.unwrap();
        assert_eq!(rows, expected.iter().copied().map(parent).collect::<Vec<_>>());
        let children = GenericRepository::<Child>::new(DatabaseRef::Sqlite(conn.clone()));
        assert!(bounded(children.Select().to_list_async()).await.unwrap().is_empty());
    }

    async fn finish(mut self, expected: &[i32]) {
        Self::assert_rows(&self.conn, expected).await;
        bounded(self.conn.close()).await.unwrap();
        let reopened = Arc::new(bounded(SqliteConnection::open(&self.path)).await.unwrap());
        Self::assert_rows(&reopened, expected).await;
        bounded(reopened.close()).await.unwrap();
        let dir = self.path.parent().unwrap().to_path_buf();
        self.cleanup_armed = true;
        drop(self);
        assert!(!dir.exists(), "settled ordinary fixture directory must be removed");
    }
}

impl Drop for OrdinaryFixture {
    fn drop(&mut self) {
        if self.cleanup_armed {
            std::fs::remove_dir_all(self.path.parent().unwrap())
                .expect("failed to remove settled ordinary fixture directory");
        }
    }
}

#[tokio::test]
async fn ordinary_insert_cancel_before_reservation_never_dispatches() {
    let fixture = OrdinaryFixture::new().await;
    OrdinaryFixture::assert_rows(&fixture.conn, &[50]).await;
    let mut first = fixture.conn.transaction_hooks.gate(Phase::OrdinaryInsert);
    let conn = fixture.conn.clone();
    let writer = tokio::spawn(async move { Fixture::repo(&conn).insert_async(&parent(1)).await });
    first.wait().await; // the first ordinary worker owns the connection and permit
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut cancelled = Box::pin(repo.insert_async(&value));
    assert!(futures::poll!(&mut cancelled).is_pending());
    drop(cancelled); // cancelled while the first worker still holds the reservation
    first.release();
    bounded(writer).await.unwrap().unwrap();
    OrdinaryFixture::assert_rows(&fixture.conn, &[1, 50]).await;
    bounded(repo.insert_async(&parent(3))).await.unwrap();
    drop(repo);
    fixture.finish(&[1, 3, 50]).await;
}

#[tokio::test]
async fn ordinary_insert_cancel_after_worker_entry_settles_before_successor() {
    let fixture = OrdinaryFixture::new().await;
    OrdinaryFixture::assert_rows(&fixture.conn, &[50]).await;
    let mut dispatched = fixture.conn.transaction_hooks.gate(Phase::OrdinaryInsert);
    let conn = fixture.conn.clone();
    let writer = tokio::spawn(async move { Fixture::repo(&conn).insert_async(&parent(1)).await });
    dispatched.wait().await; // actual worker entry after reservation and permit
    writer.abort();
    assert!(bounded(writer).await.unwrap_err().is_cancelled());
    let repo = Fixture::repo(&fixture.conn);
    let value = parent(2);
    let mut successor = Box::pin(repo.insert_async(&value));
    assert!(futures::poll!(&mut successor).is_pending());
    // Consumer cancellation does not assert rollback. Release the worker once.
    dispatched.release();
    bounded(successor).await.unwrap();
    drop(repo);
    fixture.finish(&[1, 2, 50]).await;
}
