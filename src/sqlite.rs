//! Async access to a single SQLite connection.
//! Blocking jobs are limited globally and serialized per connection.
use anyhow::Result;
use rusqlite::Connection;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::{Mutex, Semaphore};

const MAX_BLOCKING_JOBS: usize = 8;
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);
static BLOCKING_JOBS: Semaphore = Semaphore::const_new(MAX_BLOCKING_JOBS);

pub struct SqliteConnection {
    inner: Arc<Mutex<Connection>>,
}

impl SqliteConnection {
    pub(crate) async fn open(path: &Path) -> Result<Self> {
        let path = path.to_path_buf();
        let permit = BLOCKING_JOBS.acquire().await?;
        let connection = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let connection = Connection::open(path)?;
            connection.busy_timeout(BUSY_TIMEOUT)?;
            connection.pragma_update(None, "foreign_keys", true)?;
            Ok::<_, rusqlite::Error>(connection)
        }).await??;
        Ok(Self { inner: Arc::new(Mutex::new(connection)) })
    }

    /// Execute trusted SQL (such as schema setup). Do not interpolate user values.
    ///
    /// A started batch may finish even if the awaiting task is cancelled.
    /// This method does not provide atomic batch or transaction guarantees.
    pub async fn execute_batch(&self, sql: &str) -> Result<()> {
        let sql = sql.to_owned();
        let connection = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            connection.execute_batch(&sql)
        }).await??;
        Ok(())
    }
}
