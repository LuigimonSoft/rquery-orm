use rquery_orm::{connect_sqlite, DatabaseRef, DbKind, SqliteConnectionError, SqliteBatchError};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> anyhow::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "rquery-sqlite-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn sqlite_connection_reports_kind_and_executes_schema() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    assert!(matches!(db.kind(), DbKind::Sqlite));
    let DatabaseRef::Sqlite(conn) = db else {
        anyhow::bail!("expected a SQLite connection");
    };
    conn.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY); INSERT INTO Probe VALUES (1);").await?;
    assert!(conn.execute_batch("INSERT INTO Probe VALUES (1);").await.is_err());
    Ok(())
}

#[tokio::test]
async fn sqlite_memory_connections_are_isolated() -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(first) = connect_sqlite(":memory:").await? else {
        anyhow::bail!("expected a SQLite connection");
    };
    let DatabaseRef::Sqlite(second) = connect_sqlite(":memory:").await? else {
        anyhow::bail!("expected a SQLite connection");
    };
    first.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY);").await?;
    assert!(second.execute_batch("INSERT INTO Probe VALUES (1);").await.is_err());
    second.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY); INSERT INTO Probe VALUES (1);").await?;
    first.execute_batch("INSERT INTO Probe VALUES (1);").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_file_persists_across_reopen() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    let path = directory.0.join("database.sqlite");
    {
        let DatabaseRef::Sqlite(conn) = connect_sqlite(&path).await? else {
            anyhow::bail!("expected a SQLite connection");
        };
        conn.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY); INSERT INTO Probe VALUES (1);").await?;
    }
    assert!(path.is_file());
    {
        let DatabaseRef::Sqlite(conn) = connect_sqlite(&path).await? else {
            anyhow::bail!("expected a SQLite connection");
        };
        conn.execute_batch("CREATE TEMP TABLE Saved (N INTEGER CHECK(N = 1)); INSERT INTO Saved SELECT COUNT(*) FROM Probe WHERE Id = 1; INSERT INTO Probe VALUES (2);").await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_open_invalid_parent_returns_error() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    assert!(matches!(connect_sqlite(directory.0.join("missing").join("database.sqlite")).await, Err(SqliteConnectionError::Open(_))));
    Ok(())
}

#[tokio::test]
async fn sqlite_foreign_keys_enabled_by_default() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    for path in [PathBuf::from(":memory:"), directory.0.join("foreign.sqlite")] {
        let DatabaseRef::Sqlite(conn) = connect_sqlite(path).await? else {
            anyhow::bail!("expected a SQLite connection");
        };
        conn.execute_batch("CREATE TABLE Parent (Id INTEGER PRIMARY KEY); CREATE TABLE Child (ParentId INTEGER REFERENCES Parent(Id));").await?;
        assert!(conn.execute_batch("INSERT INTO Child VALUES (1);").await.is_err());
        conn.execute_batch("INSERT INTO Parent VALUES (1); INSERT INTO Child VALUES (1);").await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_busy_wait_is_bounded() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    let path = directory.0.join("busy.sqlite");
    let DatabaseRef::Sqlite(conn) = connect_sqlite(&path).await? else {
        anyhow::bail!("expected a SQLite connection");
    };
    conn.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY);").await?;
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let locker = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let lock = rusqlite::Connection::open(path)?;
        lock.execute_batch("BEGIN IMMEDIATE; INSERT INTO Probe VALUES (1);")?;
        ready_tx.send(()).map_err(|_| anyhow::anyhow!("test cancelled"))?;
        let _ = release_rx.recv_timeout(Duration::from_secs(15));
        lock.execute_batch("ROLLBACK;")?;
        Ok(())
    });
    ready_rx.await?;
    let start = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(10),
        conn.execute_batch("INSERT INTO Probe VALUES (2);")).await;
    let elapsed = start.elapsed();
    let _ = release_tx.send(());
    let error = result?.expect_err("contended write must fail");
    assert!(elapsed >= Duration::from_millis(1500) && elapsed < Duration::from_secs(10), "unexpected busy wait: {elapsed:?}");
    assert!(error.chain().any(|cause| matches!(
        cause.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::SqliteFailure(code, _)) if code.code == rusqlite::ErrorCode::DatabaseBusy
    )), "expected SQLITE_BUSY");
    locker.await??;
    conn.execute_batch("INSERT INTO Probe VALUES (2);").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_rejects_empty_path() {
    assert!(matches!(connect_sqlite("").await, Err(SqliteConnectionError::EmptyPath)));
}

#[tokio::test]
async fn sqlite_unfinished_batch_rolls_back() -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(conn) = connect_sqlite(":memory:").await? else {
        anyhow::bail!("expected a SQLite connection");
    };
    conn.execute_batch("CREATE TABLE Probe (Id INTEGER PRIMARY KEY);").await?;
    let error = conn.execute_batch("BEGIN; INSERT INTO Probe VALUES (1);").await.expect_err("unfinished transaction");
    assert!(matches!(error.downcast_ref::<SqliteBatchError>(), Some(SqliteBatchError::UnfinishedTransaction)));
    conn.execute_batch("INSERT INTO Probe VALUES (1);").await?;
    assert!(conn.execute_batch("BEGIN; INSERT INTO Probe VALUES (2); INSERT INTO Probe VALUES (1);").await.is_err());
    conn.execute_batch("INSERT INTO Probe VALUES (2);").await?;
    Ok(())
}

#[cfg(unix)]
#[tokio::test]
async fn sqlite_file_prefix_is_literal() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    // Absolute paths containing a colon are valid on Unix. A URI prefix
    // with mode=memory must not silently create a memory-only database.
    let uri = format!("file:{}?mode=memory", directory.0.join("probe.sqlite").display());
    assert!(matches!(connect_sqlite(uri).await, Err(SqliteConnectionError::Open(_))));
    Ok(())
}

#[tokio::test]
async fn sqlite_explicit_close_releases_file_and_invalidates_shared_handle() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    let path = directory.0.join("close.sqlite");
    let DatabaseRef::Sqlite(conn) = connect_sqlite(&path).await? else {
        anyhow::bail!("expected a SQLite connection");
    };
    let shared = conn.clone();
    conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE Probe (Id INTEGER PRIMARY KEY); INSERT INTO Probe VALUES (1);").await?;
    conn.close().await?;
    assert!(matches!(
        shared.execute_batch("INSERT INTO Probe VALUES (2);").await
            .expect_err("closed handle must reject work").downcast_ref::<SqliteBatchError>(),
        Some(SqliteBatchError::Unusable)
    ));
    // Close is idempotent across shared handles.
    shared.close().await?;
    let reopened = rusqlite::Connection::open(&path)?;
    let count: i64 = reopened.query_row("SELECT COUNT(*) FROM Probe WHERE Id = 1", [], |row| row.get(0))?;
    assert_eq!(count, 1);
    reopened.close().map_err(|(_, error)| error)?;
    // On Windows this also detects a lingering native file handle.
    std::fs::remove_file(&path)?;
    Ok(())
}

#[test]
fn sqlite_last_handle_can_outlive_runtime() -> anyhow::Result<()> {
    let directory = TempDirectory::new()?;
    let path = directory.0.join("shutdown.sqlite");
    let wal = directory.0.join("shutdown.sqlite-wal");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let conn = runtime.block_on(async {
        let DatabaseRef::Sqlite(conn) = connect_sqlite(&path).await? else {
            anyhow::bail!("expected a SQLite connection");
        };
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE Probe (Id INTEGER PRIMARY KEY); INSERT INTO Probe VALUES (1);").await?;
        Ok::<_, anyhow::Error>(conn)
    })?;
    assert!(wal.is_file(), "WAL must exist while the native handle is open");
    drop(runtime);
    drop(conn);
    let start = Instant::now();
    while wal.exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!wal.exists(), "last-handle drop must close SQLite after runtime shutdown");
    let reopened = rusqlite::Connection::open(&path)?;
    let count: i64 = reopened.query_row("SELECT COUNT(*) FROM Probe WHERE Id = 1", [], |row| row.get(0))?;
    assert_eq!(count, 1);
    Ok(())
}
