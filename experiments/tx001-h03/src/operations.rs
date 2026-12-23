//! Redacted, in-memory diagnostics of local operation boundaries.
//! A first poll is not proof of network dispatch or remote completion.
use crate::capture::Failure;
use super::supervision::Cancellation;
use super::journal::BlockingDisposition;
use std::{future::Future, io};
use tokio::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AttemptState {
    #[default] NotReached,
    CancelledBeforePoll,
    DeadlineBeforePoll,
    StartedUnconfirmed,
    ReturnedOk,
    ReturnedError(Failure),
    ReturnedLateOk,
    ReturnedLateError(Failure),
}

pub(crate) enum Attempt<T> {
    Cancelled,
    Deadline,
    Returned(Result<T, Failure>),
    Late(Result<T, Failure>),
}
impl<T> Attempt<T> {
    // Late observations never become timely metadata. Acquisition callers
    // separately retain a late returned owner for explicit disposal.
    pub(crate) fn observation(self, deadline: Failure) -> Result<Option<T>, Failure> {
        match self {
            Self::Cancelled => Ok(None),
            Self::Deadline | Self::Late(_) => Err(deadline),
            Self::Returned(result) => result.map(Some),
        }
    }
}

// Check the cancellation and deadline at first poll as well as before
// constructing the timeout. Once polled, do not cancel on a signal;
// the original absolute cutoff remains the only time limit.
pub(crate) async fn attempt<T, F>(state: &mut AttemptState, deadline: Instant,
    cancel: Option<&Cancellation>, future: F) -> Attempt<T>
where F: Future<Output = Result<T, Failure>> {
    attempt_with_clock(state, deadline, cancel, future, Instant::now).await
}

pub(crate) async fn attempt_with_clock<T, F, N>(state: &mut AttemptState, deadline: Instant,
    cancel: Option<&Cancellation>, future: F, now: N) -> Attempt<T>
where F: Future<Output = Result<T, Failure>>, N: Fn() -> Instant {
    if cancel.is_some_and(Cancellation::requested) {
        *state = AttemptState::CancelledBeforePoll;
        return Attempt::Cancelled;
    }
    if now() >= deadline {
        *state = AttemptState::DeadlineBeforePoll;
        return Attempt::Deadline;
    }
    let result = tokio::time::timeout_at(deadline, async {
        if cancel.is_some_and(Cancellation::requested) {
            *state = AttemptState::CancelledBeforePoll;
            return Attempt::Cancelled;
        }
        if now() >= deadline {
            *state = AttemptState::DeadlineBeforePoll;
            return Attempt::Deadline;
        }
        *state = AttemptState::StartedUnconfirmed;
        let result = future.await;
        if now() >= deadline {
            *state = match &result {
                Ok(_) => AttemptState::ReturnedLateOk,
                Err(e) => AttemptState::ReturnedLateError(*e),
            };
            Attempt::Late(result)
        } else {
            *state = match &result {
                Ok(_) => AttemptState::ReturnedOk,
                Err(e) => AttemptState::ReturnedError(*e),
            };
            Attempt::Returned(result)
        }
    }).await;
    match result {
        Ok(result) => result,
        Err(_) => {
            if *state == AttemptState::NotReached { *state = AttemptState::DeadlineBeforePoll; }
            Attempt::Deadline
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct SessionProgress {
    pub tls_setup: AttemptState,
    pub tcp_connect: AttemptState,
    pub driver_connect: AttemptState,
    pub basic_observation: AttemptState,
    pub transport_observation: AttemptState,
    pub local_released: bool,
    pub transport_wait: AttemptState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TerminalAttempt {
    #[default] NotAttempted,
    ReturnedOk,
    Failed { kind: io::ErrorKind, work: BlockingDisposition },
}

#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub dedicated: SessionProgress,
    pub observer: SessionProgress,
    pub terminal: TerminalAttempt,
    // Sampled by the owner after settlement, not an atomic proof that no
    // cancellation was requested later. Never use Finished as that proof.
    pub cancellation_at_owner_return: bool,
}

impl Progress {
    pub(crate) fn observe_owner_return(&mut self, cancel: &Cancellation, journal: &mut super::journal::Journal) {
        self.cancellation_at_owner_return = cancel.requested();
        if self.cancellation_at_owner_return { journal.retire(); }
    }
}

pub(crate) enum Acquisition<T> {
    Cancelled,
    Failed(Failure),
    Acquired { owner: T, late: bool },
}

impl<T> Acquisition<T> {
    pub(crate) fn from_driver(attempt: Attempt<T>) -> Self {
        match attempt {
            Attempt::Cancelled => Self::Cancelled,
            Attempt::Deadline | Attempt::Late(Err(_)) => Self::Failed(Failure::ConnectDeadline),
            Attempt::Returned(Err(e)) => Self::Failed(e),
            Attempt::Returned(Ok(owner)) => Self::Acquired { owner, late: false },
            Attempt::Late(Ok(owner)) => Self::Acquired { owner, late: true },
        }
    }
}
