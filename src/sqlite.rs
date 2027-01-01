//! Async access to a single SQLite connection.
use anyhow::Result;
use rusqlite::{params_from_iter, types::Value, Connection, OpenFlags};
use crate::query::SqlParam;
use crate::sqlite_mapping::OwnedSqliteRow;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::{Mutex, Semaphore};

const MAX_BLOCKING_JOBS: usize = 8;
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);
static BLOCKING_JOBS: Semaphore = Semaphore::const_new(MAX_BLOCKING_JOBS);

/// Failures while opening and configuring a SQLite connection.
#[derive(Debug, thiserror::Error)]
pub enum SqliteConnectionError {
    #[error("SQLite path must not be empty")]
    EmptyPath,
    #[error("SQLite database open failed")]
    Open(#[source] rusqlite::Error),
    #[error("SQLite connection configuration failed")]
    Setup(#[source] rusqlite::Error),
    #[error("SQLite blocking worker unavailable")]
    WorkerUnavailable,
    #[error("SQLite blocking worker failed")]
    Worker(#[source] tokio::task::JoinError),
}

#[derive(Debug, thiserror::Error)]
pub enum SqliteBatchError {
    #[error("SQLite batch left an unfinished transaction; changes rolled back")]
    UnfinishedTransaction,
    #[error("SQLite rollback failed; connection discarded")]
    Rollback(#[source] rusqlite::Error),
    #[error("SQLite connection is closed or unusable")]
    Unusable,
}

/// SELECT execution errors. Driver error messages and SQL/values are not exposed.
#[derive(Debug, thiserror::Error)]
pub enum SqliteQueryError {
    #[error("SQLite entity mapping is not enabled")]
    MappingNotEnabled,
    #[error("SQLite SELECT requires a read-only statement")]
    NotReadOnly,
    #[error("SQLite query preparation failed")]
    Prepare,
    #[error("SQLite query execution failed")]
    Execute,
    #[error("SQLite query row could not be read")]
    Read,
    #[error("SQLite blocking worker unavailable")]
    WorkerUnavailable,
    #[error("SQLite blocking worker failed")]
    Worker,
}

/// Failures from SQLite INSERT terminals.
/// SQL, bound values and raw driver diagnostics are not exposed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqliteInsertError {
    #[error("SQLite entity INSERT mapping is not enabled")]
    MappingNotEnabled,
    #[error("SQLite INSERT requires explicit non-identity keys")]
    ExplicitKeyRequired,
    #[error("Generated-key INSERT is supported only on SQLite")]
    BackendUnsupported,
    #[error("SQLite generated-key INSERT requires one generated INTEGER PRIMARY KEY")]
    GeneratedKeyRequired,
    #[error("SQLite generated-key INSERT validation failed")]
    Validation,
    #[error("SQLite INSERT requires a non-NULL bound key")]
    MissingKeyValue,
    #[error("SQLite INSERT contains a duplicate column")]
    DuplicateColumn,
    #[error("SQLite INSERT preparation failed")]
    Prepare,
    #[error("SQLite INSERT execution failed")]
    Execute,
    #[error("SQLite INSERT database is busy")]
    Busy,
    #[error("SQLite INSERT constraint violation")]
    ConstraintViolation,
    #[error("SQLite INSERT did not affect exactly one row")]
    AffectedRows,
    #[error("SQLite blocking worker unavailable")]
    WorkerUnavailable,
    #[error("SQLite blocking worker failed")]
    Worker,
}

/// Errors from the SQLite explicit-key UPDATE terminal.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqliteUpdateError {
    #[error("SQLite entity UPDATE mapping is not enabled")]
    MappingNotEnabled,
    #[error("SQLite UPDATE requires explicit non-identity keys")]
    ExplicitKeyRequired,
    #[error("SQLite UPDATE requires a non-NULL bound key")]
    MissingKeyValue,
    #[error("SQLite UPDATE contains a duplicate column")]
    DuplicateColumn,
    #[error("SQLite UPDATE has no writable columns")]
    NoUpdateColumns,
    #[error("SQLite UPDATE preparation failed")]
    Prepare,
    #[error("SQLite UPDATE execution failed")]
    Execute,
    #[error("SQLite UPDATE database is busy")]
    Busy,
    #[error("SQLite UPDATE constraint violation")]
    ConstraintViolation,
    #[error("SQLite UPDATE affected more than one row")]
    AffectedRows,
    #[error("SQLite blocking worker unavailable")]
    WorkerUnavailable,
    #[error("SQLite blocking worker failed")]
    Worker,
}


/// Errors from the SQLite explicit-key DELETE terminal.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqliteDeleteError {
    #[error("SQLite entity DELETE mapping is not enabled")]
    MappingNotEnabled,
    #[error("SQLite DELETE requires exactly one explicit non-identity key")]
    ExplicitKeyRequired,
    #[error("SQLite DELETE requires a non-NULL bound key")]
    MissingKeyValue,
    #[error("SQLite DELETE preparation failed")]
    Prepare,
    #[error("SQLite DELETE execution failed")]
    Execute,
    #[error("SQLite DELETE database is busy")]
    Busy,
    #[error("SQLite DELETE constraint violation")]
    ConstraintViolation,
    #[error("SQLite DELETE affected more than one row")]
    AffectedRows,
    #[error("SQLite blocking worker unavailable")]
    WorkerUnavailable,
    #[error("SQLite blocking worker failed")]
    Worker,
}

fn bind_value(param: SqlParam) -> Value {
    match param {
        SqlParam::I32(value) => Value::Integer(i64::from(value)),
        SqlParam::I64(value) => Value::Integer(value),
        SqlParam::Bool(value) => Value::Integer(if value { 1 } else { 0 }),
        SqlParam::Text(value) => Value::Text(value),
        SqlParam::Uuid(value) => Value::Text(value.to_string()),
        SqlParam::Decimal(value) => Value::Text(value.to_string()),
        SqlParam::DateTime(value) => Value::Text(value.to_string()),
        SqlParam::Bytes(value) => Value::Blob(value),
        SqlParam::Null => Value::Null,
    }
}

// Owns the native connection and ensures its destructor runs off the executor.
// In the absence of a runtime, close on a separate OS thread.
struct NativeConnection(Option<Connection>);

impl Drop for NativeConnection {
    fn drop(&mut self) {
        if let Some(connection) = self.0.take() {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn_blocking(move || drop(connection));
            } else {
                std::thread::spawn(move || drop(connection));
            }
        }
    }
}

pub struct SqliteConnection {
    inner: Arc<Mutex<NativeConnection>>,
    #[cfg(test)]
    transaction_hooks: Arc<transaction::test_support::Hooks>,
}

impl SqliteConnection {
    pub(crate) async fn open(path: &Path) -> std::result::Result<Self, SqliteConnectionError> {
        if path.as_os_str().is_empty() {
            return Err(SqliteConnectionError::EmptyPath);
        }
        // SQLite can enable URI parsing globally, independently of OpenFlags.
        // Prefix relative file: names with ./ so SQLite sees a literal path.
        let path = if path.is_relative() && path.as_os_str().to_string_lossy().starts_with("file:") {
            Path::new(".").join(path)
        } else {
            path.to_path_buf()
        };
        let permit = BLOCKING_JOBS.acquire().await
            .map_err(|_| SqliteConnectionError::WorkerUnavailable)?;
        let connection = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let connection = Connection::open_with_flags(path, flags)
                .map_err(SqliteConnectionError::Open)?;
            connection.busy_timeout(BUSY_TIMEOUT).map_err(SqliteConnectionError::Setup)?;
            connection.pragma_update(None, "foreign_keys", true)
                .map_err(SqliteConnectionError::Setup)?;
            Ok::<_, SqliteConnectionError>(NativeConnection(Some(connection)))
        }).await.map_err(SqliteConnectionError::Worker)??;
        Ok(Self {
            inner: Arc::new(Mutex::new(connection)),
            #[cfg(test)]
            transaction_hooks: Arc::new(transaction::test_support::Hooks::new()),
        })
    }

    /// Close the native connection on a blocking worker.
    ///
    /// Waits for any running operation on this handle. All shared references
    /// become unusable after a successful close. Repeated closes succeed.
    /// If SQLite reports a close error, retain the handle so close can be retried.
    /// Once dispatched, closing may finish even if the awaiting task is cancelled.
    pub async fn close(&self) -> Result<()> {
        self.reject_reentry()?;
        let mut guard = self.inner.clone().lock_owned().await;
        if guard.0.is_none() {
            return Ok(());
        }
        let permit = BLOCKING_JOBS.acquire().await?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _permit = permit;
            if let Some(connection) = guard.0.take() {
                if let Err((connection, error)) = connection.close() {
                    guard.0 = Some(connection);
                    return Err(error.into());
                }
            }
            Ok(())
        }).await?
    }

    /// Execute a read-only query on this connection's serialized blocking worker.
    /// Native statements and rows never cross the worker boundary.
    pub(crate) async fn query_rows(
        &self, sql: String, params: Vec<SqlParam>,
    ) -> Result<Vec<OwnedSqliteRow>> {
        self.reject_reentry()?;
        let guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await.map_err(|_| SqliteQueryError::WorkerUnavailable)?;
        tokio::task::spawn_blocking(move || -> Result<Vec<OwnedSqliteRow>> {
            let _permit = permit;
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            let mut statement = connection.prepare(&sql).map_err(|_| SqliteQueryError::Prepare)?;
            if !statement.readonly() {
                return Err(SqliteQueryError::NotReadOnly.into());
            }
            let columns = Arc::new(statement.column_names().into_iter().map(str::to_owned).collect::<Vec<_>>());
            let values = params.into_iter().map(bind_value).collect::<Vec<_>>();
            let mut rows = statement.query(params_from_iter(values.iter())).map_err(|_| SqliteQueryError::Execute)?;
            let mut result = Vec::new();
            while let Some(row) = rows.next().map_err(|_| SqliteQueryError::Read)? {
                let values = (0..columns.len())
                    .map(|index| row.get_ref(index).map(Into::into).map_err(|_| SqliteQueryError::Read))
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                result.push(OwnedSqliteRow { columns: columns.clone(), values });
            }
            Ok(result)
        }).await.map_err(|_| SqliteQueryError::Worker)?
    }

    /// Execute a repository-generated single INSERT on the serialized worker.
    /// Once dispatched, a write may complete even if its caller is cancelled.
    pub(crate) async fn insert_row(&self, sql: String, params: Vec<SqlParam>) -> Result<()> {
        self.reject_reentry()?;
        let guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await.map_err(|_| SqliteInsertError::WorkerUnavailable)?;
        #[cfg(test)]
        let hooks = self.transaction_hooks.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _permit = permit;
            #[cfg(test)]
            hooks.pause(transaction::test_support::Phase::OrdinaryInsert);
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            execute_insert_with_error_mapping(connection, sql, params, explicit_insert_error)
        }).await.map_err(|_| SqliteInsertError::Worker)?
    }

    /// Insert and consume RETURNING on the same serialized connection.
    /// Require an ordinary rowid table whose sole primary key aliases rowid.
    /// RETURNING reports the direct insert, not subsequent AFTER trigger changes.
    pub(crate) async fn insert_returning_id(&self, sql: String, params: Vec<SqlParam>, table: &'static str, key: &'static str, aliases: Vec<&'static str>) -> Result<i64> {
        self.reject_reentry()?;
        let guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await.map_err(|_| SqliteInsertError::WorkerUnavailable)?;
        tokio::task::spawn_blocking(move || -> Result<i64> {
            let _permit = permit;
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            // Resolve the same unqualified table name as INSERT (temp before main).
            // An INTEGER PRIMARY KEY DESC or WITHOUT ROWID has a pk index;
            // an actual rowid alias does not. Reject non-table and virtual targets.
            let schema: String = connection.query_row(
                "SELECT schema FROM (SELECT schema, type, wr FROM pragma_table_list WHERE name = ?1 COLLATE NOCASE AND schema IN ('temp','main') ORDER BY CASE schema WHEN 'temp' THEN 0 ELSE 1 END LIMIT 1) WHERE type = 'table' AND wr = 0",
                [table], |row| row.get(0)
            ).map_err(|_| SqliteInsertError::GeneratedKeyRequired)?;
            let valid: i64 = connection.query_row(
                "SELECT (SELECT count(*) FROM pragma_table_info(?1, ?2) WHERE pk > 0) = 1 AND EXISTS (SELECT 1 FROM pragma_table_info(?1, ?2) WHERE name = ?3 COLLATE NOCASE AND type = 'INTEGER' COLLATE NOCASE AND pk = 1) AND NOT EXISTS (SELECT 1 FROM pragma_index_list(?1, ?2) WHERE origin = 'pk')",
                rusqlite::params![table, schema, key], |row| row.get(0)
            ).map_err(|_| SqliteInsertError::GeneratedKeyRequired)?;
            if valid != 1 {
                return Err(SqliteInsertError::GeneratedKeyRequired.into());
            }
            // A real column shadows its rowid alias. Otherwise even NULL
            // supplies the identity; reject before preparing the INSERT.
            for alias in aliases {
                let physical: i64 = connection.query_row(
                    "SELECT EXISTS (SELECT 1 FROM pragma_table_xinfo(?1, ?2) WHERE name = ?3 COLLATE NOCASE)",
                    rusqlite::params![table, schema, alias], |row| row.get(0)
                ).map_err(|_| SqliteInsertError::GeneratedKeyRequired)?;
                if physical != 1 {
                    return Err(SqliteInsertError::GeneratedKeyRequired.into());
                }
            }
            let mut statement = connection.prepare(&sql).map_err(|_| SqliteInsertError::Prepare)?;
            let values = params.into_iter().map(bind_value).collect::<Vec<_>>();
            let mut rows = statement.query(params_from_iter(values.iter())).map_err(|error| explicit_insert_error(error, SqliteInsertError::Execute))?;
            let id: i64 = rows.next().map_err(|error| explicit_insert_error(error, SqliteInsertError::Execute))?
                .ok_or(SqliteInsertError::AffectedRows)?
                .get(0).map_err(|_| SqliteInsertError::Execute)?;
            // Step through completion, not just the first returned row.
            if rows.next().map_err(|error| explicit_insert_error(error, SqliteInsertError::Execute))?.is_some() {
                return Err(SqliteInsertError::AffectedRows.into());
            }
            Ok(id)
        }).await.map_err(|_| SqliteInsertError::Worker)?
    }

    /// Execute a repository-generated UPDATE. A dispatched write may finish
    /// after cancellation. The schema must enforce physical key uniqueness.
    pub(crate) async fn update_row(&self, sql: String, params: Vec<SqlParam>) -> Result<()> {
        self.reject_reentry()?;
        let guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await.map_err(|_| SqliteUpdateError::WorkerUnavailable)?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _permit = permit;
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            let mut statement = connection.prepare(&sql).map_err(|error| explicit_update_error(error, SqliteUpdateError::Prepare))?;
            let values = params.into_iter().map(bind_value).collect::<Vec<_>>();
            let affected = statement.execute(params_from_iter(values.iter()))
                .map_err(|error| explicit_update_error(error, SqliteUpdateError::Execute))?;
            if affected > 1 {
                return Err(SqliteUpdateError::AffectedRows.into());
            }
            Ok(())
        }).await.map_err(|_| SqliteUpdateError::Worker)?
    }

    /// Execute a repository-generated DELETE on the serialized worker.
    /// A dispatched write may finish after cancellation. Physical key
    /// uniqueness is required; the direct-row count is checked after execution.
    pub(crate) async fn delete_row(&self, sql: String, params: Vec<SqlParam>) -> Result<()> {
        self.reject_reentry()?;
        let guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await.map_err(|_| SqliteDeleteError::WorkerUnavailable)?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _permit = permit;
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            let mut statement = connection.prepare(&sql).map_err(|error| explicit_delete_error(error, SqliteDeleteError::Prepare))?;
            let values = params.into_iter().map(bind_value).collect::<Vec<_>>();
            let affected = statement.execute(params_from_iter(values.iter()))
                .map_err(|error| explicit_delete_error(error, SqliteDeleteError::Execute))?;
            if affected > 1 {
                return Err(SqliteDeleteError::AffectedRows.into());
            }
            Ok(())
        }).await.map_err(|_| SqliteDeleteError::Worker)?
    }

    /// Execute trusted SQL. A started batch may finish after caller cancellation.
    /// Unfinished transactions are rolled back before another caller can use
    /// this connection. Statements committed before an error are not undone.
    pub async fn execute_batch(&self, sql: &str) -> Result<()> {
        let sql = sql.to_owned();
        self.reject_reentry()?;
        let mut guard = self.inner.clone().lock_owned().await;
        let permit = BLOCKING_JOBS.acquire().await?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _permit = permit;
            let connection = guard.0.as_ref().ok_or(SqliteBatchError::Unusable)?;
            let result = connection.execute_batch(&sql);
            if !connection.is_autocommit() {
                if let Err(error) = connection.execute_batch("ROLLBACK") {
                    // Discard the native handle on this blocking worker.
                    drop(guard.0.take());
                    return Err(SqliteBatchError::Rollback(error).into());
                }
                result?;
                return Err(SqliteBatchError::UnfinishedTransaction.into());
            }
            result?;
            Ok(())
        }).await?
    }
}

fn execute_insert(connection: &Connection, sql: String, params: Vec<SqlParam>) -> Result<()> {
    execute_insert_with_error_mapping(connection, sql, params, |error, fallback| {
        match (fallback, error) {
            (SqliteInsertError::Execute, rusqlite::Error::SqliteFailure(native, _))
                if matches!(
                    native.extended_code,
                    rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
                        | rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                        | rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                ) =>
            {
                SqliteInsertError::ConstraintViolation
            }
            (fallback, _) => fallback,
        }
    })
}

fn explicit_insert_error(error: rusqlite::Error, fallback: SqliteInsertError) -> SqliteInsertError {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy) => SqliteInsertError::Busy,
        Some(rusqlite::ErrorCode::ConstraintViolation) => SqliteInsertError::ConstraintViolation,
        _ => fallback,
    }
}

fn explicit_update_error(error: rusqlite::Error, fallback: SqliteUpdateError) -> SqliteUpdateError {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy) => SqliteUpdateError::Busy,
        Some(rusqlite::ErrorCode::ConstraintViolation) => SqliteUpdateError::ConstraintViolation,
        _ => fallback,
    }
}

fn explicit_delete_error(error: rusqlite::Error, fallback: SqliteDeleteError) -> SqliteDeleteError {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy) => SqliteDeleteError::Busy,
        Some(rusqlite::ErrorCode::ConstraintViolation) => SqliteDeleteError::ConstraintViolation,
        _ => fallback,
    }
}

fn execute_insert_with_error_mapping(
    connection: &Connection,
    sql: String,
    params: Vec<SqlParam>,
    map_error: impl Fn(rusqlite::Error, SqliteInsertError) -> SqliteInsertError,
) -> Result<()> {
    let mut statement = connection.prepare(&sql)
        .map_err(|error| map_error(error, SqliteInsertError::Prepare))?;
    let values = params.into_iter().map(bind_value).collect::<Vec<_>>();
    let affected = statement.execute(params_from_iter(values.iter()))
        .map_err(|error| map_error(error, SqliteInsertError::Execute))?;
    if affected != 1 {
        return Err(SqliteInsertError::AffectedRows.into());
    }
    Ok(())
}

mod transaction;
pub use transaction::{SqliteTransaction, SqliteTransactionError, SqliteTransactionRepository};

#[cfg(test)]
mod explicit_insert_error_tests {
    use super::*;
    use rusqlite::ffi;

    #[test]
    fn explicit_insert_classification_preserves_stage_fallbacks() {
        for preparing in [true, false] {
            let fallback = || if preparing {
                SqliteInsertError::Prepare
            } else {
                SqliteInsertError::Execute
            };
            for code in [ffi::SQLITE_BUSY, ffi::SQLITE_BUSY_SNAPSHOT] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_insert_error(error, fallback()), SqliteInsertError::Busy));
            }
            for code in [ffi::SQLITE_CONSTRAINT, ffi::SQLITE_CONSTRAINT_PRIMARYKEY] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_insert_error(error, fallback()), SqliteInsertError::ConstraintViolation));
            }
            for error in [
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_LOCKED), None),
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR), None),
                rusqlite::Error::InvalidQuery,
            ] {
                let error = explicit_insert_error(error, fallback());
                if preparing {
                    assert!(matches!(error, SqliteInsertError::Prepare));
                } else {
                    assert!(matches!(error, SqliteInsertError::Execute));
                }
            }
        }
    }
}


#[cfg(test)]
mod explicit_update_delete_error_tests {
    use super::*;
    use rusqlite::ffi;

    #[test]
    fn explicit_update_classification_preserves_stage_fallbacks() {
        for preparing in [true, false] {
            let fallback = || if preparing {
                SqliteUpdateError::Prepare
            } else {
                SqliteUpdateError::Execute
            };
            for code in [ffi::SQLITE_BUSY, ffi::SQLITE_BUSY_SNAPSHOT] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_update_error(error, fallback()), SqliteUpdateError::Busy));
            }
            for code in [ffi::SQLITE_CONSTRAINT, ffi::SQLITE_CONSTRAINT_PRIMARYKEY] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_update_error(error, fallback()), SqliteUpdateError::ConstraintViolation));
            }
            for error in [
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_LOCKED), None),
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR), None),
                rusqlite::Error::InvalidQuery,
            ] {
                let error = explicit_update_error(error, fallback());
                if preparing {
                    assert!(matches!(error, SqliteUpdateError::Prepare));
                } else {
                    assert!(matches!(error, SqliteUpdateError::Execute));
                }
            }
        }
    }

    #[test]
    fn explicit_delete_classification_preserves_stage_fallbacks() {
        for preparing in [true, false] {
            let fallback = || if preparing {
                SqliteDeleteError::Prepare
            } else {
                SqliteDeleteError::Execute
            };
            for code in [ffi::SQLITE_BUSY, ffi::SQLITE_BUSY_SNAPSHOT] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_delete_error(error, fallback()), SqliteDeleteError::Busy));
            }
            for code in [ffi::SQLITE_CONSTRAINT, ffi::SQLITE_CONSTRAINT_PRIMARYKEY] {
                let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
                assert!(matches!(explicit_delete_error(error, fallback()), SqliteDeleteError::ConstraintViolation));
            }
            for error in [
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_LOCKED), None),
                rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR), None),
                rusqlite::Error::InvalidQuery,
            ] {
                let error = explicit_delete_error(error, fallback());
                if preparing {
                    assert!(matches!(error, SqliteDeleteError::Prepare));
                } else {
                    assert!(matches!(error, SqliteDeleteError::Execute));
                }
            }
        }
    }
}
