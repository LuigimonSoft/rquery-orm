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
