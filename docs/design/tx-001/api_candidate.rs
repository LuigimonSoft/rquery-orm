#![allow(dead_code)]
// TX-001 candidate only. Compile as a standalone library; not part of RQuery.
use std::{future::Future, pin::Pin};

pub type TxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InsertFailure {
    Validation, IneligibleKey, NativeRejected, UnexpectedRowCount, ScopeFailed,
}

// The real API should use the existing sanitized error classification for native
// rejection. Never carry driver diagnostics or rejected values in this type.
pub enum Cause<E> {
    Insert(InsertFailure),
    Callback(E),
}

#[non_exhaustive]
pub enum TxFailure<E> {
    Acquire,
    Begin,
    RolledBack(Cause<E>),
    RollbackUnconfirmed(Cause<E>),
    CommitRejected,
    CommitOutcomeUnknown,
}

// E is caller-owned. Public formatting must not expose E or the original SQL/values.
impl<E> std::fmt::Debug for TxFailure<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Acquire => "Acquire",
            Self::Begin => "Begin",
            Self::RolledBack(_) => "RolledBack",
            Self::RollbackUnconfirmed(_) => "RollbackUnconfirmed",
            Self::CommitRejected => "CommitRejected",
            Self::CommitOutcomeUnknown => "CommitOutcomeUnknown",
        })
    }
}

// A private implementation provides the scoped object; applications cannot
// construct or clone a handle that participates in an RQuery transaction.
pub trait ScopedInsert<T>: Send {
    fn insert_async<'a>(&'a mut self, entity: &'a T)
        -> TxFuture<'a, Result<(), InsertFailure>>;
}

// Proposed method shape for a future sealed adapter; not a public trait proposal.
// T is one mapped entity type per callback for the first increment.
pub trait ProposedServerTransactions {
    fn transaction<'a, T, R, E, F>(&'a self, callback: F)
        -> TxFuture<'a, Result<R, TxFailure<E>>>
    where
        T: Send + Sync + 'static,
        R: Send + 'static,
        E: Send + 'static,
        F: for<'tx> FnOnce(&'tx mut (dyn ScopedInsert<T> + 'tx))
            -> TxFuture<'tx, Result<R, E>> + Send + 'a;
}

// Standalone type-check example; no engine code or driver configuration.
pub struct Probe { pub id: i32, pub label: String }

pub async fn example(adapter: &impl ProposedServerTransactions)
    -> Result<(), TxFailure<InsertFailure>>
{
    adapter.transaction::<Probe, (), InsertFailure, _>(|scope| {
        Box::pin(async move {
            scope.insert_async(&Probe { id: 10, label: "first".into() }).await?;
            scope.insert_async(&Probe { id: 11, label: "second".into() }).await?;
            Ok(())
        })
    }).await
}
