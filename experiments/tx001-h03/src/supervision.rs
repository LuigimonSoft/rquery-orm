//! Owner task survives cancellation of a borrowed consumer wait.
//! No execution authority, no remote-disposition inference.
use crate::capture::PairCapture;
use super::journal::{CancelledCapture, CoordinationError, Journal};
use std::{future::Future, sync::{Arc, atomic::{AtomicBool, Ordering}}};
use tokio::task::JoinHandle;

#[derive(Clone)]
pub(crate) struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub(crate) fn requested(&self) -> bool { self.0.load(Ordering::Acquire) }
    fn request(&self) { self.0.store(true, Ordering::Release); }
}

struct CancelOnDrop { signal: Cancellation, armed: bool }
impl Drop for CancelOnDrop {
    fn drop(&mut self) { if self.armed { self.signal.request(); } }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OwnerJoinError { AlreadyJoined, Panicked, Aborted }

pub(crate) struct OwnerSupervisor<T> {
    signal: Cancellation,
    handle: Option<JoinHandle<T>>,
}

impl<T: Send + 'static> OwnerSupervisor<T> {
    pub(crate) fn start<F, Fut>(owner: F) -> Self
    where F: FnOnce(Cancellation) -> Fut + Send + 'static,
        Fut: Future<Output = T> + Send + 'static {
        let signal = Cancellation(Arc::new(AtomicBool::new(false)));
        let worker_signal = signal.clone();
        let handle = tokio::spawn(async move { owner(worker_signal).await });
        Self { signal, handle: Some(handle) }
    }

    pub(crate) fn request_cancel(&self) { self.signal.request(); }
    pub(crate) fn cancellation_requested(&self) -> bool { self.signal.requested() }
    pub(crate) fn retains_handle(&self) -> bool { self.handle.is_some() }

    // Borrow the handle, never move it into a cancellable consumer future.
    // Dropping a polled wait requests cancellation; a later wait can still join.
    pub(crate) async fn wait(&mut self) -> Result<T, OwnerJoinError> {
        let handle = self.handle.as_mut().ok_or(OwnerJoinError::AlreadyJoined)?;
        let mut guard = CancelOnDrop { signal: self.signal.clone(), armed: true };
        let result = handle.await;
        guard.armed = false;
        self.handle.take();
        result.map_err(|e| if e.is_panic() { OwnerJoinError::Panicked } else { OwnerJoinError::Aborted })
    }
}
impl<T> Drop for OwnerSupervisor<T> {
    fn drop(&mut self) {
        // Losing the supervisor itself is exceptional, not a settled outcome.
        self.signal.request();
        if let Some(handle) = self.handle.take() { handle.abort(); }
    }
}

pub(crate) enum CaptureRun {
    Finished(Result<PairCapture, CoordinationError>),
    Cancelled(CancelledCapture),
    // Same conservative disposition report, without asserting cancellation.
    DeadlineInterrupted(CancelledCapture),
}
pub(crate) struct OwnedCapture {
    pub journal: Journal,
    pub result: CaptureRun,
    pub progress: super::operations::Progress,
    pub exceptional: super::exceptional::WriteDisposition,
}
