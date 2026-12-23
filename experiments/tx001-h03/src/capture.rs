//! In-memory capture boundary for the disposable H03 fixtures.
//! No file output, credentials, arbitrary SQL, or production routes.
#![allow(dead_code)]
use crate::evidence::{Engine, Isolation, LocalDisposition, TransportDisposition, CONNECT_SECONDS,
    QUERY_SECONDS, CLOSE_SECONDS, GLOBAL_SECONDS};
use std::time::Duration;
use tokio::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role { Dedicated, Observer }

impl Role {
    pub(crate) fn login(self) -> &'static str {
        match self { Self::Dedicated => "h03_dedicated", Self::Observer => "h03_observer" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    ConnectDeadline, AcquireUnattributed, QueryDeadline, MetadataUnavailable,
    InvalidMetadata, WrongDatabase, WrongRole, PreconditionFailed, CloseUnconfirmed, PeerUnavailable,
}

// Absolute budget shared by both sessions of one engine. Reserve time to close
// both clients before starting any new connection or query.
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    end: Instant,
    #[cfg(test)]
    clock: Option<(Instant, &'static std::sync::atomic::AtomicU64)>,
}
impl Budget {
    pub(crate) fn new() -> Self {
        Self { end: Instant::now() + Duration::from_secs(GLOBAL_SECONDS),
            #[cfg(test)] clock: None }
    }
    pub(crate) fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some((origin, elapsed_ms)) = self.clock {
            return origin + Duration::from_millis(elapsed_ms.load(std::sync::atomic::Ordering::SeqCst));
        }
        Instant::now()
    }
    fn deadline_at(&self, now: Instant, seconds: u64, reserve: u64) -> Instant {
        let remaining = self.end.saturating_duration_since(now)
            .saturating_sub(Duration::from_secs(reserve));
        now + remaining.min(Duration::from_secs(seconds))
    }
    fn within(&self, seconds: u64, reserve: u64) -> Duration {
        let now = self.now();
        self.deadline_at(now, seconds, reserve).saturating_duration_since(now)
    }
    pub(crate) fn connect(&self) -> Duration { self.within(CONNECT_SECONDS, 2 * CLOSE_SECONDS) }
    pub(crate) fn query(&self) -> Duration { self.within(QUERY_SECONDS, 2 * CLOSE_SECONDS) }
    pub(crate) fn close(&self) -> Duration { self.within(CLOSE_SECONDS, 0) }
    // Pass the absolute cutoff to the actual close wait rather than
    // reconstructing a relative deadline after intervening scheduling.
    pub(crate) fn close_deadline(&self, role: Role) -> Instant {
        self.deadline_at(self.now(), CLOSE_SECONDS, if role == Role::Dedicated { CLOSE_SECONDS } else { 0 })
    }
    pub(crate) fn close_for(&self, role: Role) -> Duration {
        let now = self.now();
        self.deadline_at(now, CLOSE_SECONDS, if role == Role::Dedicated { CLOSE_SECONDS } else { 0 })
            .saturating_duration_since(now)
    }
    pub(crate) fn journal_deadline(&self, reserve: u64) -> Instant {
        self.deadline_at(self.now(), 5, reserve)
    }
    #[cfg(test)]
    pub(crate) fn ending_at(end: Instant) -> Self { Self { end, clock: None } }
    // Logical time only controls budget decisions. Real filesystem work and
    // its worker timeout remain real. Tests advance time explicitly.
    #[cfg(test)]
    pub(crate) fn with_test_clock(origin: Instant, total: Duration,
        elapsed_ms: &'static std::sync::atomic::AtomicU64) -> Self {
        Self { end: origin + total, clock: Some((origin, elapsed_ms)) }
    }
}

// Do not use Debug/Display on captured values. They are transient until
// a reviewed canonicalization and evidence writer supplies digests/references.
#[derive(Clone)]
pub(crate) struct Metadata {
    pub database: String,
    pub login: String,
    pub version: String,
    pub process_id: u64,
    // Stable session lifetime: backend_start (PG) or login_time (SQL Server).
    pub lifetime: String,
    // Independently observed SQL Server connect_time; never folded into lifetime.
    pub transport_lifetime: Option<String>,
    pub isolation: Isolation,
    pub encrypted: Option<bool>,
    pub tls_version: Option<String>,
    pub tls_cipher: Option<String>,
    pub rcsi: Option<bool>,
}

#[derive(Clone)]
pub(crate) struct Capture {
    pub engine: Engine,
    pub role: Role,
    pub metadata: Option<Metadata>,
    pub failure: Option<Failure>,
    pub local: Option<LocalDisposition>,
    pub transport: Option<TransportDisposition>,
}

impl Capture {
    pub(crate) fn not_acquired(engine: Engine, role: Role, failure: Failure) -> Self {
        Self { engine, role, metadata: None, failure: Some(failure), local: None, transport: None }
    }
    pub(crate) fn acquired(engine: Engine, role: Role) -> Self {
        Self { engine, role, metadata: None, failure: None, local: None, transport: None }
    }
    pub(crate) fn record(&mut self, metadata: Metadata, database: &str) {
        self.failure = if metadata.database != database { Some(Failure::WrongDatabase) }
            else if metadata.login != self.role.login() { Some(Failure::WrongRole) }
            else if metadata.process_id == 0 || metadata.lifetime.is_empty()
                || metadata.version.is_empty() { Some(Failure::InvalidMetadata) }
            else if metadata.encrypted.is_none() { Some(Failure::MetadataUnavailable) }
            else if metadata.encrypted != Some(true) || metadata.isolation != Isolation::ReadCommitted
                || (self.engine == Engine::SqlServer && metadata.rcsi != Some(true)) {
                Some(Failure::PreconditionFailed)
            } else { None };
        self.metadata = Some(metadata);
    }
    pub(crate) fn finish(&mut self, transport: TransportDisposition) {
        self.local = Some(LocalDisposition::Released);
        self.transport = Some(transport);
        if transport == TransportDisposition::Unconfirmed && self.failure.is_none() {
            self.failure = Some(Failure::CloseUnconfirmed);
        }
    }
}

// Only fixed observations have this type; no runtime PASS is emitted.
// The existing evidence::Session requires authentic evidence refs and independent
// fixture/TLS/permission proofs. Never construct them from configuration flags.
pub(crate) async fn bounded<T, F: std::future::Future<Output = T>>(
    duration: Duration, error: Failure, future: F,
) -> Result<T, Failure> {
    if duration.is_zero() { return Err(error); }
    bounded_until(Instant::now() + duration, error, future).await
}

pub(crate) async fn bounded_until<T, F: std::future::Future<Output = T>>(
    deadline: Instant, error: Failure, future: F,
) -> Result<T, Failure> {
    if Instant::now() >= deadline { return Err(error); }
    let result = tokio::time::timeout_at(deadline, future).await.map_err(|_| error)?;
    if Instant::now() >= deadline { return Err(error); }
    Ok(result)
}

#[derive(Clone)]
pub(crate) struct PairCapture {
    pub dedicated: Capture,
    pub observer: Capture,
    // IDs alone are not proof of independently attested fixture identity.
    pub distinct_ids: Option<bool>,
}
impl PairCapture {
    pub(crate) fn new(mut dedicated: Capture, mut observer: Capture) -> Self {
        let distinct_ids = match (&dedicated.metadata, &observer.metadata) {
            (Some(a), Some(b)) => Some(a.process_id != 0 && b.process_id != 0 && a.process_id != b.process_id),
            _ => None,
        };
        if distinct_ids == Some(false) {
            if dedicated.failure.is_none() { dedicated.failure = Some(Failure::PreconditionFailed); }
            if observer.failure.is_none() { observer.failure = Some(Failure::PreconditionFailed); }
        }
        Self { dedicated, observer, distinct_ids }
    }
}
