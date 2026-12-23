//! Fixed local PostgreSQL fixture. No arbitrary destinations or SQL.
#![allow(dead_code)]
use crate::capture::{bounded, bounded_until, Budget, Capture, Failure, Metadata, PairCapture, Role};
use crate::persistence::journal::{Journal, Settlement, Stage};
use crate::persistence::supervision::{Cancellation, CaptureRun, OwnedCapture, OwnerSupervisor};
use crate::evidence::{Engine, Isolation, TransportDisposition, CLOSE_SECONDS};
use std::net::{IpAddr, Ipv4Addr};
use tokio::task::JoinHandle;
pub(crate) const DATABASE: &str = "rquery_tx001_h03_pg";
const QUERY: &str = "SELECT current_database()::text, current_user::text, current_setting('server_version'), pg_backend_pid(), a.backend_start::text, current_setting('transaction_isolation'), s.ssl, s.version, s.cipher FROM pg_stat_activity a LEFT JOIN pg_stat_ssl s ON a.pid=s.pid WHERE a.pid=pg_backend_pid()";

fn config(role: Role, password: &str) -> tokio_postgres::Config {
    let mut c = tokio_postgres::Config::new();
    c.host("localhost").hostaddr(IpAddr::V4(Ipv4Addr::LOCALHOST))
        .port(5432).dbname(DATABASE).user(role.login()).password(password)
        .ssl_mode(tokio_postgres::config::SslMode::Require);
    c
}

struct Session {
    client: Option<tokio_postgres::Client>,
    transport: Option<JoinHandle<Result<(), tokio_postgres::Error>>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.client.take();
        if let Some(task) = self.transport.take() { task.abort(); }
    }
}

impl Session {
    async fn acquire(role: Role, password: &str, budget: &Budget) -> Result<Self, Failure> {
        // TLS setup is local but may block. Keep it outside the async
        // executor and within the same acquisition cutoff. A timed-out
        // builder may complete later, but cannot initiate a connection.
        let duration = budget.connect();
        if duration.is_zero() { return Err(Failure::ConnectDeadline); }
        let cutoff = tokio::time::Instant::now() + duration;
        let tls = bounded(duration, Failure::ConnectDeadline, async {
            tokio::task::spawn_blocking(|| native_tls::TlsConnector::builder().build()).await
        }).await?.map_err(|_| Failure::AcquireUnattributed)?
            .map_err(|_| Failure::AcquireUnattributed)?;
        let cfg = config(role, password);
        let (client, connection) = bounded(cutoff.saturating_duration_since(tokio::time::Instant::now()),
            Failure::ConnectDeadline, cfg.connect(postgres_native_tls::MakeTlsConnector::new(tls)))
            .await?.map_err(|_| Failure::AcquireUnattributed)?;
        Ok(Self { client: Some(client), transport: Some(tokio::spawn(connection)) })
    }

    async fn observe(&self, budget: &Budget) -> Result<Metadata, Failure> {
        let client = self.client.as_ref().ok_or(Failure::MetadataUnavailable)?;
        let row = bounded(budget.query(), Failure::QueryDeadline, client.query_one(QUERY, &[]))
            .await?.map_err(|_| Failure::MetadataUnavailable)?;
        let get = |_| Failure::InvalidMetadata;
        let pid: i32 = row.try_get(3).map_err(get)?;
        let isolation: String = row.try_get(5).map_err(get)?;
        let encrypted: Option<bool> = row.try_get(6).map_err(get)?;
        let tls_version: Option<String> = row.try_get(7).map_err(get)?;
        let tls_cipher: Option<String> = row.try_get(8).map_err(get)?;
        // An encrypted row lacking its mandatory protocol/cipher is incomplete.
        let encrypted = if encrypted == Some(true)
            && (tls_version.as_deref().unwrap_or("").is_empty()
                || tls_cipher.as_deref().unwrap_or("").is_empty()) { None } else { encrypted };
        Ok(Metadata {
            database: row.try_get(0).map_err(get)?,
            login: row.try_get(1).map_err(get)?,
            version: row.try_get(2).map_err(get)?,
            process_id: u64::try_from(pid).map_err(|_| Failure::InvalidMetadata)?,
            lifetime: row.try_get(4).map_err(get)?, transport_lifetime: None,
            isolation: if isolation == "read committed" { Isolation::ReadCommitted } else { Isolation::Other },
            encrypted, tls_version, tls_cipher, rcsi: None,
        })
    }

    async fn close(mut self, budget: &Budget, role: Role) -> TransportDisposition {
        drop(self.client.take());
        // Keep the handle owned by self even while awaiting so cancellation
        // invokes Drop and aborts rather than detaching the connection task.
        let disposition = match self.transport.as_mut() {
            Some(task) => match bounded_until(budget.close_deadline(role), Failure::CloseUnconfirmed, task).await {
                Ok(Ok(Ok(()))) => TransportDisposition::ClosedObserved,
                _ => TransportDisposition::Unconfirmed,
            },
            None => TransportDisposition::Unconfirmed,
        };
        if let Some(task) = self.transport.take() {
            if disposition == TransportDisposition::Unconfirmed { task.abort(); }
        }
        disposition
    }
}

async fn observe_capture(session: &Session, role: Role, budget: &Budget) -> Capture {
    let mut result = Capture::acquired(Engine::PostgreSql, role);
    match session.observe(budget).await {
        Ok(m) => result.record(m, DATABASE),
        Err(e) => result.failure = Some(e),
    }
    result
}

// The consumer owns a supervisor, not the resource-owning future.
pub(crate) fn start_capture(dedicated_password: String, observer_password: String,
    mut journal: Journal) -> OwnerSupervisor<OwnedCapture> {
    OwnerSupervisor::start(move |cancel| async move {
        let result = capture_pair(&dedicated_password, &observer_password, &mut journal, &cancel).await;
        OwnedCapture { journal, result }
    })
}

async fn capture_pair(dedicated_password: &str, observer_password: &str,
    journal: &mut Journal, cancel: &Cancellation) -> CaptureRun {
    let budget = journal.budget().unwrap_or_else(Budget::new);
    let mut a = None;
    let mut b = None;
    let mut first = Capture::not_acquired(Engine::PostgreSql, Role::Dedicated, Failure::PeerUnavailable);
    let mut second = Capture::not_acquired(Engine::PostgreSql, Role::Observer, Failure::PeerUnavailable);

    // Only this scope acquires or queries. Any journal failure exits it;
    // resources remain owned by the outer scope for explicit settlement.
    let work = async {
        if journal.budget().is_none() { return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "timed journal required")); }
        journal.require_new(Engine::PostgreSql)?;
        if cancel.requested() { return Ok(()); }
        journal.phase_timed(Role::Dedicated, Stage::Acquire, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        match Session::acquire(Role::Dedicated, dedicated_password, &budget).await {
            Ok(owner) => {
                a = Some(owner);
                first = Capture::acquired(Engine::PostgreSql, Role::Dedicated);
            }
            Err(error) => {
                first.failure = Some(error);
                journal.snapshot_timed(&first, 2 * CLOSE_SECONDS).await?;
                journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
                return Ok(());
            }
        }
        journal.phase_timed(Role::Dedicated, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
        journal.phase_timed(Role::Dedicated, Stage::Observe, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        first = observe_capture(a.as_ref().expect("owned session"), Role::Dedicated, &budget).await;
        journal.snapshot_timed(&first, 2 * CLOSE_SECONDS).await?;
        // F05: no observer acquisition after a detected mandatory failure
        // or any failed persistence checkpoint.
        if cancel.requested() { return Ok(()); }
        if first.failure.is_some() {
            journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
            return Ok(());
        }
        journal.phase_timed(Role::Observer, Stage::Acquire, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        match Session::acquire(Role::Observer, observer_password, &budget).await {
            Ok(owner) => {
                b = Some(owner);
                second = Capture::acquired(Engine::PostgreSql, Role::Observer);
            }
            Err(error) => {
                second.failure = Some(error);
                journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
                return Ok(());
            }
        }
        journal.phase_timed(Role::Observer, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
        journal.phase_timed(Role::Observer, Stage::Observe, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        second = observe_capture(b.as_ref().expect("owned session"), Role::Observer, &budget).await;
        journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
        Ok(())
    }.await;

    // Preserve the first observed cause and separate journal error. A failed
    // checkpoint must not bypass either owned resource's close attempt.
    let mut settlement = Settlement::new(&first, &second, work);
    if cancel.requested() {
        journal.retire();
        settlement.close_cancelled_owned(a, &mut first, |owner| owner.close(&budget, Role::Dedicated)).await;
    } else {
        settlement.close_owned(journal, a, &mut first, |owner| owner.close(&budget, Role::Dedicated)).await;
    }
    if cancel.requested() {
        journal.retire();
        settlement.close_cancelled_owned(b, &mut second, |owner| owner.close(&budget, Role::Observer)).await;
    } else {
        settlement.close_owned(journal, b, &mut second, |owner| owner.close(&budget, Role::Observer)).await;
    }
    if cancel.requested() {
        journal.retire();
        CaptureRun::Cancelled(settlement.cancelled(journal, &first, &second))
    } else {
        CaptureRun::Finished(settlement.finish_timed(journal, first, second).await)
    }
}
