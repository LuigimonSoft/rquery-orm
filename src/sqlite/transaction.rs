//! SQLite-only callback transactions.
use super::{execute_insert, NativeConnection, SqliteBatchError, SqliteConnection};
#[cfg(not(test))]
use super::BLOCKING_JOBS;
use anyhow::Result;
use rusqlite::{Connection, ErrorCode};
use std::{future::Future, marker::PhantomData, pin::Pin, sync::Arc};
use tokio::sync::{Mutex, OwnedMutexGuard};

#[cfg(test)]
pub(super) mod test_support;
#[cfg(test)]
use test_support::{Hooks, Phase};

tokio::task_local! {
    static CALLBACK_CONNECTION: usize;
}

/// Transaction lifecycle failures. Native SQL and bound values are not exposed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SqliteTransactionError {
    #[error("SQLite transaction callback cannot reenter its reserved connection")]
    Reentrant,
    #[error("Nested SQLite transaction callbacks are not supported")]
    Nested,
    #[error("SQLite transaction is no longer active")]
    Inactive,
    #[error("SQLite transaction BEGIN failed ({0:?})")]
    Begin(Option<ErrorCode>),
    #[error("SQLite transaction COMMIT failed ({0:?})")]
    Commit(Option<ErrorCode>),
    #[error("SQLite transaction blocking worker failed")]
    Worker,
    #[error("SQLite transaction rollback failed ({code:?}); connection discarded")]
    Cleanup {
        code: Option<ErrorCode>,
        #[source]
        primary: anyhow::Error,
    },
}

fn code(error: &rusqlite::Error) -> Option<ErrorCode> {
    error.sqlite_error_code()
}

// A reservation is never released accidentally with a live native transaction.
// If a queued cleanup task is dropped (e.g. runtime shutdown), discard instead.
struct Reservation(Option<OwnedMutexGuard<NativeConnection>>, #[cfg(test)] Arc<Hooks>);

impl Reservation {
    fn connection(&self) -> Result<&Connection> {
        Ok(self.0.as_ref().and_then(|guard| guard.0.as_ref())
            .ok_or(SqliteBatchError::Unusable)?)
    }

    fn release(&mut self) {
        drop(self.0.take());
    }

    fn rollback(&mut self) -> std::result::Result<(), Option<ErrorCode>> {
        if let Some(connection) = self.0.as_ref().and_then(|guard| guard.0.as_ref()) {
            if !connection.is_autocommit() {
                #[cfg(test)]
                self.1.pause(Phase::Rollback);
                #[cfg(test)]
                let result = self.1.rollback(connection);
                #[cfg(not(test))]
                let result = connection.execute_batch("ROLLBACK");
                if let Err(error) = result {
                    let code = code(&error);
                    // Drop on the current blocking worker before releasing the reservation.
                    if let Some(guard) = &mut self.0 {
                        drop(guard.0.take());
                    }
                    self.release();
                    return Err(code);
                }
            }
        }
        self.release();
        Ok(())
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(mut guard) = self.0.take() {
            // Fail closed if cleanup could not be scheduled or was interrupted.
            // Keep the mutex until physical close has completed.
            if let Some(connection) = guard.0.take() {
                std::thread::spawn(move || {
                    drop(connection);
                    drop(guard);
                });
            }
        }
    }
}

struct State {
    reservation: Option<Reservation>,
}

impl State {
    fn reservation(&mut self) -> Result<&mut Reservation> {
        self.reservation.as_mut().ok_or_else(|| SqliteTransactionError::Inactive.into())
    }

    fn active(&mut self) -> Result<&Connection> {
        let connection = self.reservation()?.connection()?;
        if connection.is_autocommit() {
            return Err(SqliteTransactionError::Inactive.into());
        }
        Ok(connection)
    }

    fn finish(&mut self, outcome: Result<()>) -> Result<()> {
        let mut reservation = self.reservation.take().ok_or(SqliteTransactionError::Inactive)?;
        match outcome {
            Ok(()) => {
                reservation.release();
                Ok(())
            }
            Err(primary) => match reservation.rollback() {
                Ok(()) => Err(primary),
                Err(code) => Err(SqliteTransactionError::Cleanup { code, primary }.into()),
            },
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(mut reservation) = self.reservation.take() {
            // State is dropped only after all dispatched workers have released
            // their owned state guards. Keep the original mutex while cleaning up.
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    #[cfg(test)]
                    let permit = reservation.1.permits.clone().acquire_owned().await;
                    #[cfg(not(test))]
                    let permit = BLOCKING_JOBS.acquire().await;
                    if let Ok(permit) = permit {
                        let _ = tokio::task::spawn_blocking(move || {
                            let _permit = permit;
                            let _ = reservation.rollback();
                        }).await;
                    }
                });
            }
            // Without a runtime, Reservation::drop discards the native handle.
        }
    }
}

/// Borrowed transaction scope. Only explicit-key typed INSERT is supported.
pub struct SqliteTransaction {
    state: Arc<Mutex<State>>,
}

/// Repository bound to the lifetime of a SQLite transaction callback.
pub struct SqliteTransactionRepository<'tx, T> {
    tx: &'tx SqliteTransaction,
    marker: PhantomData<T>,
}

impl SqliteTransaction {
    pub fn repository<T>(&self) -> SqliteTransactionRepository<'_, T> {
        SqliteTransactionRepository { tx: self, marker: PhantomData }
    }

    async fn worker<R: Send + 'static>(
        &self,
        #[cfg(test)] phase: Phase,
        operation: impl FnOnce(&mut State) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        // A cancelled caller cannot release this guard after handoff: the
        // blocking job owns it until completion. Later work must drain it.
        let mut state = self.state.clone().lock_owned().await;
        #[cfg(test)]
        let hooks = state.reservation()?.1.clone();
        #[cfg(test)]
        let permit = {
            hooks.requested(phase);
            hooks.permits.clone().acquire_owned().await
        };
        #[cfg(not(test))]
        let permit = BLOCKING_JOBS.acquire().await;
        let permit = permit.map_err(|_| SqliteTransactionError::Worker)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            #[cfg(test)]
            hooks.pause(phase);
            operation(&mut state)
        }).await.map_err(|_| SqliteTransactionError::Worker)?
    }
}

impl<T> SqliteTransactionRepository<'_, T>
where
    T: crate::mapping::Entity
        + crate::mapping::FromRowNamed
        + crate::mapping::Validatable
        + crate::mapping::Persistable
        + Send
        + Sync,
{
    pub async fn insert_async(&self, entity: &T) -> Result<()> {
        entity.validate().map_err(|e| anyhow::anyhow!(e.join(", ")))?;
        let (sql, params) =
            crate::infrastructure::generic_repository::sqlite_explicit_insert_statement(entity)?;
        self.tx.worker(#[cfg(test)] Phase::Insert, move |state| {
            // SQLite can implicitly roll back on a statement error. Never
            // execute a subsequent statement in autocommit mode.
            execute_insert(state.active()?, sql, params)
        }).await
    }
}

impl SqliteConnection {
    pub(super) fn reject_reentry(&self) -> Result<()> {
        let identity = Arc::as_ptr(&self.inner) as usize;
        if CALLBACK_CONNECTION.try_with(|reserved| *reserved == identity).unwrap_or(false) {
            return Err(SqliteTransactionError::Reentrant.into());
        }
        Ok(())
    }

    /// Run an exclusive SQLite transaction with typed scoped INSERTs.
    ///
    /// Uses BEGIN IMMEDIATE and the existing bounded SQLite busy timeout.
    /// Callback Err rolls back; Ok commits only if the native transaction is
    /// still active. A failed rollback preserves the primary error as its source
    /// and makes all clones unusable. No automatic write retries.
    ///
    /// Direct reentry and nested callbacks on this task are rejected. Work
    /// spawned into another task does not inherit this check: never wait for
    /// ordinary operations on the reserved handle from within the callback.
    ///
    /// Dispatched scoped operations drain before later operations or completion;
    /// dropping an INSERT future does not undo its write. Before COMMIT handoff,
    /// cancellation or unwind schedules rollback while retaining the reservation.
    /// After handoff COMMIT may succeed despite cancellation. Runtime shutdown
    /// may discard the handle rather than run cleanup; process abort is excluded.
    pub async fn transaction<R, F>(&self, operation: F) -> Result<R>
    where
        R: Send + 'static,
        F: for<'tx> FnOnce(&'tx SqliteTransaction)
            -> Pin<Box<dyn Future<Output = Result<R>> + Send + 'tx>> + Send,
    {
        if CALLBACK_CONNECTION.try_with(|_| ()).is_ok() {
            return Err(SqliteTransactionError::Nested.into());
        }
        let guard = self.inner.clone().lock_owned().await;
        let tx = SqliteTransaction {
            state: Arc::new(Mutex::new(State {
                reservation: Some(Reservation(Some(guard), #[cfg(test)] self.transaction_hooks.clone())),
            })),
        };
        tx.worker(#[cfg(test)] Phase::Begin, |state| {
            let result = state.reservation()?.connection()?.execute_batch("BEGIN IMMEDIATE")
                .map_err(|error| SqliteTransactionError::Begin(code(&error)).into());
            if result.is_err() {
                state.finish(result)?;
            }
            Ok(())
        }).await?;
        let identity = Arc::as_ptr(&self.inner) as usize;
        let result = CALLBACK_CONNECTION.scope(identity, async { operation(&tx).await }).await;
        match result {
            Ok(value) => {
                tx.worker(#[cfg(test)] Phase::Commit, |state| {
                    let outcome = state.active().and_then(|connection| {
                        connection.execute_batch("COMMIT")
                            .map_err(|error| SqliteTransactionError::Commit(code(&error)).into())
                    });
                    state.finish(outcome)
                }).await?;
                Ok(value)
            }
            Err(primary) => {
                tx.worker(#[cfg(test)] Phase::FinishError, move |state| state.finish(Err(primary))).await?;
                unreachable!("rollback must return the callback error")
            }
        }
    }
}
