//! Explicit, versioned migrations on the serialized SQLite worker.
use super::{SqliteBatchError, SqliteConnection, BLOCKING_JOBS};
use anyhow::Result;
use rusqlite::{hooks::{AuthAction, AuthContext, Authorization}, Connection, ErrorCode};

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqliteMigrationError {
    #[error("SQLite migrations must be numbered consecutively from one")]
    InvalidSequence,
    #[error("SQLite schema version {found} is outside supported range 0..={supported}")]
    UnsupportedVersion { found: i32, supported: i32 },
    #[error("SQLite migrations require foreign-key enforcement to be enabled")]
    ForeignKeysDisabled,
    #[error("SQLite foreign-key enforcement check failed ({0:?})")]
    ForeignKeysCheck(Option<ErrorCode>),
    #[error("SQLite migration worker unavailable")]
    Worker,
    #[error("SQLite migration BEGIN failed ({0:?})")]
    Begin(Option<ErrorCode>),
    #[error("SQLite migration version read failed ({0:?})")]
    Version(Option<ErrorCode>),
    #[error("SQLite migration {version} failed ({code:?})")]
    Apply { version: i32, code: Option<ErrorCode> },
    #[error("SQLite migration {version} COMMIT failed ({code:?})")]
    Commit { version: i32, code: Option<ErrorCode> },
    #[error("SQLite migration rollback failed ({code:?}); connection discarded")]
    Cleanup { code: Option<ErrorCode>, #[source] primary: anyhow::Error },
}

mod sequence;
use sequence::{validate_current_version, validate_sequence};

fn authorize(ctx: AuthContext<'_>) -> Authorization {
    if ctx.database_name.is_some_and(|name| name != "main") {
        return Authorization::Deny;
    }
    match ctx.action {
        AuthAction::CreateIndex { .. }
        | AuthAction::CreateTable { .. }
        | AuthAction::CreateTrigger { .. }
        | AuthAction::CreateView { .. }
        | AuthAction::DropIndex { .. }
        | AuthAction::DropTable { .. }
        | AuthAction::DropTrigger { .. }
        | AuthAction::DropView { .. }
        | AuthAction::Insert { .. }
        | AuthAction::Update { .. }
        | AuthAction::Delete { .. }
        | AuthAction::Read { .. }
        | AuthAction::Select
        | AuthAction::Recursive => Authorization::Allow,
        AuthAction::AlterTable { database_name, .. } if database_name == "main" => Authorization::Allow,
        AuthAction::Function { function_name } if !function_name.eq_ignore_ascii_case("load_extension") => Authorization::Allow,
        _ => Authorization::Deny,
    }
}

fn require_foreign_keys(connection: &Connection) -> Result<(), SqliteMigrationError> {
    let foreign_keys: i32 = connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))
        .map_err(|e| SqliteMigrationError::ForeignKeysCheck(e.sqlite_error_code()))?;
    if foreign_keys != 1 {
        return Err(SqliteMigrationError::ForeignKeysDisabled);
    }
    Ok(())
}

fn step(connection: &Connection, migrations: &[(i32, String)], supported: i32) -> Result<bool> {
    require_foreign_keys(connection)?;
    connection.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| SqliteMigrationError::Begin(e.sqlite_error_code()))?;
    let current: i32 = connection.pragma_query_value(Some(rusqlite::DatabaseName::Main), "user_version", |row| row.get(0))
        .map_err(|e| SqliteMigrationError::Version(e.sqlite_error_code()))?;
    validate_current_version(current, supported)?;
    if current == supported {
        connection.execute_batch("COMMIT")
            .map_err(|e| SqliteMigrationError::Commit { version: current, code: e.sqlite_error_code() })?;
        return Ok(false);
    }
    let (version, sql) = &migrations[current as usize];
    connection.authorizer(Some(authorize));
    let result = connection.execute_batch(sql);
    connection.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
    result.map_err(|e| SqliteMigrationError::Apply { version: *version, code: e.sqlite_error_code() })?;
    if connection.is_autocommit() {
        return Err(SqliteMigrationError::Apply { version: *version, code: None }.into());
    }
    connection.pragma_update(Some(rusqlite::DatabaseName::Main), "user_version", version)
        .map_err(|e| SqliteMigrationError::Apply { version: *version, code: e.sqlite_error_code() })?;
    connection.execute_batch("COMMIT")
        .map_err(|e| SqliteMigrationError::Commit { version: *version, code: e.sqlite_error_code() })?;
    Ok(true)
}

impl SqliteConnection {
    /// Apply a complete ordered list of trusted immutable migrations.
    /// Requires foreign-key enforcement on the reserved connection; never changes it.
    /// The caller must exclusively own main.user_version and explicitly opt in
    /// existing databases. An in-range version does not establish provenance:
    /// no history or checksum is checked. Do not share this ledger with another
    /// migration system. Each version commits atomically. Earlier
    /// versions remain committed if a later version fails. No automatic retry.
    /// Cancellation before dispatch has no migration effects. After dispatch,
    /// the blocking worker may continue through all pending versions even if
    /// the awaiting future is dropped. Cancellation does not imply rollback.
    /// Wait for or serialize with the in-flight worker before interpreting
    /// persisted state or explicitly retrying. An independent connection may
    /// observe intermediate committed versions while that worker is running.
    pub async fn migrate(&self, migrations: &[(i32, &str)]) -> Result<()> {
        self.migrate_with_permits(migrations, &BLOCKING_JOBS).await
    }

    // Private injection point: tests can use an isolated execution semaphore.
    async fn migrate_with_permits(&self, migrations: &[(i32, &str)], permits: &'static tokio::sync::Semaphore) -> Result<()> {
        self.migrate_with_cleanup(migrations, permits, |connection| connection.execute_batch("ROLLBACK")).await
    }

    // Private injection point for exercising native rollback failures.
    async fn migrate_with_cleanup<F>(&self, migrations: &[(i32, &str)], permits: &'static tokio::sync::Semaphore, rollback: F) -> Result<()>
    where F: FnOnce(&Connection) -> rusqlite::Result<()> + Send + 'static,
    {
        self.reject_reentry()?;
        let supported = validate_sequence(migrations)?;
        let migrations: Vec<_> = migrations.iter().map(|(v, sql)| (*v, (*sql).to_owned())).collect();
        let guard = self.inner.clone().lock_owned().await;
        let permit = permits.acquire().await.map_err(|_| SqliteMigrationError::Worker)?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut guard = guard;
            let _permit = permit;
            // Own the native handle locally so unwind discards it before
            // releasing the execution permit and shared reservation.
            let connection = guard.0.take().ok_or(SqliteBatchError::Unusable)?;
            loop {
                match step(&connection, &migrations, supported) {
                    Ok(true) => continue,
                    Ok(false) => {
                        if !connection.is_autocommit() {
                            return Err(SqliteMigrationError::Worker.into());
                        }
                        guard.0 = Some(connection);
                        return Ok(());
                    }
                    Err(primary) => {
                        if !connection.is_autocommit() {
                            if let Err(error) = rollback(&connection) {
                                return Err(SqliteMigrationError::Cleanup { code: error.sqlite_error_code(), primary }.into());
                            }
                        }
                        if !connection.is_autocommit() {
                            return Err(SqliteMigrationError::Cleanup { code: None, primary }.into());
                        }
                        guard.0 = Some(connection);
                        return Err(primary);
                    }
                }
            }
        }).await.map_err(|_| SqliteMigrationError::Worker)?
    }
}

#[cfg(test)]
mod test_support {
    use super::*;
    use std::{future::{poll_fn, Future}, sync::atomic::{AtomicU64, Ordering}, task::Poll, time::Duration};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }

    #[tokio::test]
    async fn ordinary_batch_waits_for_real_migration_commit() {
        let fixture = Fixture(std::env::temp_dir().join(format!(
            "rquery-migration-waiter-{}-{}-{}.db", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        {
            let guard = db.inner.lock().await;
            let mut entered = Some(entered_tx);
            guard.0.as_ref().unwrap().commit_hook(Some(move || {
                if let Some(tx) = entered.take() {
                    if tx.send(()).is_err() { return true; }
                    // Returning true aborts the commit on test synchronization failure.
                    return release_rx.recv_timeout(Duration::from_secs(20)).is_err();
                }
                false
            }));
        }
        let migrations = [(1, "CREATE TABLE records(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(1);")];
        let mut migration = Box::pin(db.migrate(&migrations));
        // Drive the real migration future until the native worker reaches COMMIT.
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                signal = entered_rx => signal.unwrap(),
                result = &mut migration => panic!("migration completed before commit gate: {result:?}"),
            }
        }).await.unwrap();

        let mut ordinary = Box::pin(db.execute_batch("INSERT INTO records VALUES(2)"));
        // Poll the actual ordinary operation while the commit hook holds the worker.
        // Pending registers the waiter on the reserved handle without a timing guess.
        let pending = poll_fn(|cx| Poll::Ready(matches!(ordinary.as_mut().poll(cx), Poll::Pending))).await;
        assert!(pending, "ordinary operation completed inside a live migration");
        assert!(db.inner.try_lock().is_err(), "migration released the native reservation before commit");
        release_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            let (migrated, written) = tokio::join!(migration, ordinary);
            migrated.unwrap();
            written.unwrap();
        }).await.unwrap();
        db.close().await.unwrap();

        let path = fixture.0.clone();
        tokio::task::spawn_blocking(move || {
            let native = Connection::open(path).unwrap();
            assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
            let mut stmt = native.prepare("SELECT name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
            let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(schema, vec![("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())]);
            let mut stmt = native.prepare("SELECT id FROM records ORDER BY id").unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(rows, vec![1, 2]);
        }).await.unwrap();
    }

    fn cancellation_fixture() -> Fixture {
        Fixture(std::env::temp_dir().join(format!(
            "rquery-migration-cancel-{}-{}-{}.db", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }

    const CANCEL_FIRST: &str = "CREATE TABLE records(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(1);";
    const CANCEL_SECOND: &str = "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO extra VALUES(2);";

    async fn assert_cancel_state(fixture: &Fixture, committed: bool) {
        let path = fixture.0.clone();
        tokio::task::spawn_blocking(move || {
            let native = Connection::open(path).unwrap();
            assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), if committed { 2 } else { 0 });
            let mut stmt = native.prepare("SELECT name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
            let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            if committed {
                assert_eq!(schema, vec![
                    ("extra".to_owned(), "CREATE TABLE extra(id INTEGER PRIMARY KEY)".to_owned()),
                    ("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned()),
                ]);
                let mut stmt = native.prepare("SELECT id FROM records ORDER BY id").unwrap();
                assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap(), vec![1, 3]);
                let mut stmt = native.prepare("SELECT id FROM extra ORDER BY id").unwrap();
                assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap(), vec![2]);
            } else {
                assert!(schema.is_empty());
            }
        }).await.unwrap();
    }

    #[tokio::test]
    async fn cancellation_before_native_reservation_has_no_effect() {
        let fixture = cancellation_fixture();
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        let guard = db.inner.lock().await;
        let migrations = [(1, CANCEL_FIRST), (2, CANCEL_SECOND)];
        let mut migration = Box::pin(db.migrate(&migrations));
        assert!(poll_fn(|cx| Poll::Ready(matches!(migration.as_mut().poll(cx), Poll::Pending))).await);
        drop(migration);
        drop(guard);
        tokio::time::timeout(Duration::from_secs(10), db.execute_batch("SELECT 1")).await.unwrap().unwrap();
        db.close().await.unwrap();
        assert_cancel_state(&fixture, false).await;
    }

    #[tokio::test]
    async fn cancellation_after_dispatch_retains_worker_and_finishes_pending_versions() {
        let fixture = cancellation_fixture();
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        {
            let guard = db.inner.lock().await;
            let mut entered = Some(entered_tx);
            guard.0.as_ref().unwrap().commit_hook(Some(move || {
                if let Some(tx) = entered.take() {
                    if tx.send(()).is_err() { return true; }
                    return release_rx.recv_timeout(Duration::from_secs(20)).is_err();
                }
                false
            }));
        }
        let migrations = [(1, CANCEL_FIRST), (2, CANCEL_SECOND)];
        let mut migration = Box::pin(db.migrate(&migrations));
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                signal = entered_rx => signal.unwrap(),
                result = &mut migration => panic!("migration completed before cancellation gate: {result:?}"),
            }
        }).await.unwrap();
        drop(migration);
        // The awaiting future is gone, but the dispatched native worker owns the reservation.
        let mut ordinary = Box::pin(db.execute_batch("INSERT INTO records SELECT 3 FROM extra WHERE id=2"));
        assert!(poll_fn(|cx| Poll::Ready(matches!(ordinary.as_mut().poll(cx), Poll::Pending))).await);
        assert!(db.inner.try_lock().is_err());
        release_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(10), ordinary).await.unwrap().unwrap();
        // Explicit retry is a no-op after the detached worker has finished both versions.
        tokio::time::timeout(Duration::from_secs(10), db.migrate(&migrations)).await.unwrap().unwrap();
        db.close().await.unwrap();
        assert_cancel_state(&fixture, true).await;
    }

    #[tokio::test]
    async fn cancellation_while_waiting_for_execution_permit_releases_reservation() {
        // Dedicated semaphore: no interference with global worker capacity or other tests.
        static PERMITS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let fixture = cancellation_fixture();
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        let held = PERMITS.acquire().await.unwrap();
        let migrations = [(1, CANCEL_FIRST), (2, CANCEL_SECOND)];
        let mut migration = Box::pin(db.migrate_with_permits(&migrations, &PERMITS));
        assert!(poll_fn(|cx| Poll::Ready(matches!(migration.as_mut().poll(cx), Poll::Pending))).await);
        assert!(db.inner.try_lock().is_err(), "migration must own the native reservation while waiting for the permit");
        assert_eq!(PERMITS.available_permits(), 0);
        let mut ordinary = Box::pin(db.execute_batch("SELECT 1"));
        assert!(poll_fn(|cx| Poll::Ready(matches!(ordinary.as_mut().poll(cx), Poll::Pending))).await);
        drop(migration);
        // The ordinary waiter must finish even while the isolated permit remains held.
        tokio::time::timeout(Duration::from_secs(10), ordinary).await.unwrap().unwrap();
        assert!(db.inner.try_lock().is_ok(), "cancelled migration retained the native reservation");
        drop(held);
        assert_eq!(PERMITS.available_permits(), 1);
        db.close().await.unwrap();
        assert_cancel_state(&fixture, false).await;
    }

    #[tokio::test]
    async fn rollback_failure_discards_handle_and_preserves_redacted_primary_error() {
        let fixture = cancellation_fixture();
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let migrations = [(1, CANCEL_FIRST), (2, "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO extra VALUES(2); INSERT INTO missing_private_table VALUES('private_fixture_literal');")];
        let mut migration = Box::pin(db.migrate_with_cleanup(&migrations, &BLOCKING_JOBS, move |connection| {
            assert!(!connection.is_autocommit(), "rollback must run inside the failed migration transaction");
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(20)).unwrap();
            // Obtain an actual driver error by denying the native rollback only
            // on this synthetic connection, not by manufacturing an error value.
            connection.authorizer(Some(|_: AuthContext<'_>| Authorization::Deny));
            let result = connection.execute_batch("ROLLBACK");
            connection.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
            assert!(result.is_err());
            assert!(!connection.is_autocommit());
            result
        }));
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                signal = entered_rx => signal.unwrap(),
                result = &mut migration => panic!("migration completed before rollback gate: {result:?}"),
            }
        }).await.unwrap();
        let mut batch = Box::pin(db.execute_batch("INSERT INTO records VALUES(99)"));
        let mut query = Box::pin(db.query_rows("SELECT id FROM records".to_owned(), vec![]));
        assert!(poll_fn(|cx| Poll::Ready(matches!(batch.as_mut().poll(cx), Poll::Pending))).await);
        assert!(poll_fn(|cx| Poll::Ready(matches!(query.as_mut().poll(cx), Poll::Pending))).await);
        assert!(db.inner.try_lock().is_err());
        release_tx.send(()).unwrap();
        let (migration_result, batch_result, query_result) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(migration, batch, query)
        }).await.unwrap();
        let error = migration_result.unwrap_err();
        match error.downcast_ref::<SqliteMigrationError>() {
            Some(SqliteMigrationError::Cleanup { code: Some(code), primary }) => {
                assert_eq!(*code, rusqlite::ErrorCode::AuthorizationForStatementDenied);
                assert!(matches!(primary.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Apply { version: 2, code: Some(_) })));
            }
            other => panic!("unexpected cleanup error: {other:?}"),
        }
        let diagnostic = format!("{error:#} {error:?}");
        for secret in ["missing_private_table", "private_fixture_literal", "INSERT INTO", "not authorized", "no such table"] {
            assert!(!diagnostic.contains(secret), "unredacted migration diagnostic");
        }
        assert!(matches!(batch_result.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
        assert!(matches!(query_result.err().expect("discarded query must fail").downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
        db.close().await.unwrap();
        let path = fixture.0.clone();
        tokio::task::spawn_blocking(move || {
            let native = Connection::open(path).unwrap();
            assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
            let mut stmt = native.prepare("SELECT name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
            let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(schema, vec![("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())]);
            let mut stmt = native.prepare("SELECT id FROM records ORDER BY id").unwrap();
            assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap(), vec![1]);
        }).await.unwrap();
    }

    // Preserve the original fixture metadata to reproduce the early return.
    #[derive(crate::Entity, Debug)]
    #[table(name = "records")]
    struct LegacyCleanupRecord {
        #[key(name = "id")]
        id: i32,
    }

    #[derive(crate::Entity, Debug)]
    #[table(name = "records", sqlite)]
    struct CleanupRecord {
        #[key(name = "id")]
        id: i32,
    }

    async fn cleanup_waiters(discard: bool) {
        use crate::{Crud, DatabaseRef, GenericRepository, QueryExecutor, SqlParam};
        use std::sync::Arc;
        let fixture = cancellation_fixture();
        let db = Arc::new(SqliteConnection::open(&fixture.0).await.unwrap());
        let repo = GenericRepository::<CleanupRecord>::new(DatabaseRef::Sqlite(db.clone()));
        use crate::{Entity, FromRowNamed, Persistable};
        let table = CleanupRecord::table();
        assert_eq!(table.name, "records");
        assert_eq!(table.keys.len(), 1);
        assert_eq!(table.keys[0].column, "id");
        assert!(!table.keys[0].is_identity);
        assert!(CleanupRecord::supports_sqlite());
        assert_eq!(CleanupRecord { id: 3 }.sqlite_insert_values(), Some(vec![("id", SqlParam::I32(3))]));
        assert!(!LegacyCleanupRecord::supports_sqlite());
        let legacy = GenericRepository::<LegacyCleanupRecord>::new(DatabaseRef::Sqlite(db.clone()));
        // Confirm the actual typed read/write paths on the same file and handle
        // before testing their behavior while the migration owns the reservation.
        tokio::time::timeout(Duration::from_secs(10), async {
            db.migrate(&[(1, CANCEL_FIRST)]).await.unwrap();
            assert_eq!(repo.get_by_key_async(SqlParam::I32(1)).await.unwrap().unwrap().id, 1);
            assert!(repo.get_by_key_async(SqlParam::I32(2)).await.unwrap().is_none());
            repo.insert_async(&CleanupRecord { id: 5 }).await.unwrap();
            assert_eq!(repo.get_by_key_async(SqlParam::I32(5)).await.unwrap().unwrap().id, 5);
            db.execute_batch("DELETE FROM records WHERE id=5").await.unwrap();
        }).await.unwrap();
        let reader = repo.clone();
        let writer = repo.clone();
        let later = repo.clone();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let migrations = [(1, CANCEL_FIRST), (2, "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(2); INSERT INTO missing_private_table VALUES('private_fixture_literal');")];
        let mut migration = Box::pin(db.migrate_with_cleanup(&migrations, &BLOCKING_JOBS, move |connection| {
            assert!(!connection.is_autocommit());
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(20)).unwrap();
            if discard {
                connection.authorizer(Some(|_: AuthContext<'_>| Authorization::Deny));
            }
            let result = connection.execute_batch("ROLLBACK");
            if discard {
                connection.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
                assert!(result.is_err());
                assert!(!connection.is_autocommit());
            } else {
                assert!(result.is_ok());
                assert!(connection.is_autocommit());
            }
            result
        }));
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                signal = entered_rx => signal.unwrap(),
                result = &mut migration => panic!("migration completed before cleanup gate: {result:?}"),
            }
        }).await.unwrap();
        let entity = CleanupRecord { id: 3 };
        let mut read = Box::pin(reader.get_by_key_async(SqlParam::I32(2)));
        let mut write = Box::pin(writer.insert_async(&entity));
        let mut close = Box::pin(db.close());
        // Reproduce the CI #279 early return with the original non-opt-in
        // metadata, while the same migration reservation is still held.
        let mut legacy_read = Box::pin(legacy.get_by_key_async(SqlParam::I32(2)));
        let early = poll_fn(|cx| Poll::Ready(legacy_read.as_mut().poll(cx))).await;
        eprintln!("CI #279 original fixture read poll: {early:?}");
        assert!(matches!(early, Poll::Ready(Err(ref error)) if matches!(error.downcast_ref::<crate::SqliteQueryError>(), Some(crate::SqliteQueryError::MappingNotEnabled))));
        let read_poll = poll_fn(|cx| Poll::Ready(read.as_mut().poll(cx))).await;
        assert!(matches!(read_poll, Poll::Pending), "typed read completed before cleanup: {read_poll:?}");
        let write_poll = poll_fn(|cx| Poll::Ready(write.as_mut().poll(cx))).await;
        assert!(matches!(write_poll, Poll::Pending), "typed write completed before cleanup: {write_poll:?}");
        // Close is queued only in the discard case; the positive control must
        // leave the handle open for a subsequent repository operation.
        if discard {
            assert!(poll_fn(|cx| Poll::Ready(matches!(close.as_mut().poll(cx), Poll::Pending))).await);
        }
        assert!(db.inner.try_lock().is_err());
        release_tx.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            let (migrated, read_result, write_result) = tokio::join!(migration, read, write);
            let error = migrated.unwrap_err();
            if discard {
                assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Cleanup { primary, .. }) if matches!(primary.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Apply { version: 2, .. }))));
                assert!(matches!(read_result.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
                assert!(matches!(write_result.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
                close.await.unwrap();
                assert!(matches!(later.get_by_key_async(SqlParam::I32(1)).await.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
                assert!(matches!(later.insert_async(&CleanupRecord { id: 4 }).await.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
            } else {
                assert!(matches!(error.downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Apply { version: 2, .. })));
                assert!(read_result.unwrap().is_none(), "typed read observed rolled-back data");
                write_result.unwrap();
                assert_eq!(later.get_by_key_async(SqlParam::I32(3)).await.unwrap().unwrap().id, 3);
                later.insert_async(&CleanupRecord { id: 4 }).await.unwrap();
                db.execute_batch("PRAGMA foreign_keys").await.unwrap();
                close.await.unwrap();
            }
        }).await.unwrap();
        let path = fixture.0.clone();
        tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || {
            let native = Connection::open(path).unwrap();
            assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
            let mut stmt = native.prepare("SELECT name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
            let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(schema, vec![("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())]);
            let mut stmt = native.prepare("SELECT id FROM records ORDER BY id").unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(rows, if discard { vec![1] } else { vec![1, 3, 4] });
        })).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn failed_cleanup_releases_typed_waiters_and_close_without_reviving_clones() {
        cleanup_waiters(true).await;
    }

    #[tokio::test]
    async fn successful_rollback_releases_typed_waiters_and_preserves_clone_reuse() {
        cleanup_waiters(false).await;
    }

    #[tokio::test]
    async fn cleanup_panic_discards_reserved_connection_and_settles_waiters() {
        static PERMITS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let fixture = cancellation_fixture();
        let db = SqliteConnection::open(&fixture.0).await.unwrap();
        db.migrate(&[(1, CANCEL_FIRST)]).await.unwrap();
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let migrations = [(1, CANCEL_FIRST), (2, "CREATE TABLE extra(id INTEGER PRIMARY KEY); INSERT INTO records VALUES(2); INSERT INTO missing_panic_fixture VALUES(3);")];
        let mut migration = Box::pin(db.migrate_with_cleanup(&migrations, &PERMITS, move |connection| {
            assert!(!connection.is_autocommit());
            assert_eq!(connection.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
            assert_eq!(connection.query_row("SELECT count(*) FROM records WHERE id=2", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
            // Synthetic cleanup hook: the original migration hook is already removed.
            connection.authorizer(Some(|_: AuthContext<'_>| Authorization::Deny));
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(20)).unwrap();
            panic!("synthetic migration cleanup panic");
        }));
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                signal = entered_rx => signal.unwrap(),
                result = &mut migration => panic!("migration completed before panic gate: {result:?}"),
            }
        }).await.unwrap();
        let mut cancelled = Box::pin(db.execute_batch("INSERT INTO records VALUES(99)"));
        assert!(poll_fn(|cx| Poll::Ready(matches!(cancelled.as_mut().poll(cx), Poll::Pending))).await);
        drop(cancelled);
        let mut waiter = Box::pin(db.query_rows("SELECT id FROM records".to_owned(), vec![]));
        assert!(poll_fn(|cx| Poll::Ready(matches!(waiter.as_mut().poll(cx), Poll::Pending))).await);
        assert!(db.inner.try_lock().is_err());
        assert_eq!(PERMITS.available_permits(), 0);
        release_tx.send(()).unwrap();
        let (migration_result, waiter_result) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(migration, waiter)
        }).await.unwrap();
        let discarded = db.inner.lock().await.0.is_none();
        let later = tokio::time::timeout(Duration::from_secs(10), db.execute_batch("SELECT 1")).await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), db.close()).await.unwrap().unwrap();
        tokio::time::timeout(Duration::from_secs(10), db.close()).await.unwrap().unwrap();
        let path = fixture.0.clone();
        tokio::time::timeout(Duration::from_secs(10), tokio::task::spawn_blocking(move || {
            let native = Connection::open(path).unwrap();
            assert_eq!(native.query_row("PRAGMA main.user_version", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
            let mut stmt = native.prepare("SELECT name, sql FROM main.sqlite_schema ORDER BY name").unwrap();
            let schema = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(schema, vec![("records".to_owned(), "CREATE TABLE records(id INTEGER PRIMARY KEY)".to_owned())]);
            let mut stmt = native.prepare("SELECT id FROM records ORDER BY id").unwrap();
            assert_eq!(stmt.query_map([], |r| r.get::<_, i64>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap(), vec![1]);
        })).await.unwrap().unwrap();
        assert_eq!(PERMITS.available_permits(), 1);
        assert!(matches!(migration_result.unwrap_err().downcast_ref::<SqliteMigrationError>(), Some(SqliteMigrationError::Worker)));
        assert!(discarded, "panicked cleanup returned an uncertain native connection");
        assert!(matches!(waiter_result.err().expect("discarded waiter must fail").downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
        assert!(matches!(later.unwrap_err().downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::Unusable)));
    }
}
