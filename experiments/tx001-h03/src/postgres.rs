//! Fixed local PostgreSQL fixture. No arbitrary destinations or SQL.
#![allow(dead_code)]
use crate::capture::{bounded, Budget, Capture, Failure, Metadata, PairCapture, Role};
use crate::persistence::journal::{Journal, Stage};
use std::io;
use crate::evidence::{Engine, Isolation, TransportDisposition};
use std::net::{IpAddr, Ipv4Addr};
use tokio::task::JoinHandle;
const DATABASE: &str = "rquery_tx001_h03_pg";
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
        let tls = native_tls::TlsConnector::builder().build()
            .map_err(|_| Failure::AcquireUnattributed)?;
        let cfg = config(role, password);
        let (client, connection) = bounded(budget.connect(), Failure::ConnectDeadline,
            cfg.connect(postgres_native_tls::MakeTlsConnector::new(tls)))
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
            lifetime: row.try_get(4).map_err(get)?,
            isolation: if isolation == "read committed" { Isolation::ReadCommitted } else { Isolation::Other },
            encrypted, tls_version, tls_cipher, rcsi: None,
        })
    }

    async fn close(mut self, budget: &Budget) -> TransportDisposition {
        drop(self.client.take());
        // Keep the handle owned by self even while awaiting so cancellation
        // invokes Drop and aborts rather than detaching the connection task.
        let disposition = match self.transport.as_mut() {
            Some(task) => match bounded(budget.close(), Failure::CloseUnconfirmed, task).await {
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

pub(crate) async fn capture_pair(dedicated_password: &str, observer_password: &str,
    journal: &mut Journal) -> io::Result<PairCapture> {
    journal.require_new(Engine::PostgreSql)?;
    let budget = Budget::new();
    journal.phase(Role::Dedicated, Stage::Acquire)?;
    let a = match Session::acquire(Role::Dedicated, dedicated_password, &budget).await {
        Ok(s) => s,
        Err(e) => {
            let first = Capture::not_acquired(Engine::PostgreSql, Role::Dedicated, e);
            let second = Capture::not_acquired(Engine::PostgreSql, Role::Observer, Failure::PeerUnavailable);
            journal.snapshot(&first)?;
            journal.snapshot(&second)?;
            return journal.finish(PairCapture::new(first, second));
        }
    };
    journal.phase(Role::Dedicated, Stage::Acquired)?;
    journal.phase(Role::Dedicated, Stage::Observe)?;
    let mut first = observe_capture(&a, Role::Dedicated, &budget).await;
    journal.snapshot(&first)?;
    // Preserve F05: no observer acquisition after a detected mandatory failure.
    if first.failure.is_some() {
        let second = Capture::not_acquired(Engine::PostgreSql, Role::Observer, Failure::PeerUnavailable);
        journal.snapshot(&second)?;
        journal.phase(Role::Dedicated, Stage::Close)?;
        first.finish(a.close(&budget).await);
        journal.snapshot(&first)?;
        return journal.finish(PairCapture::new(first, second));
    }
    journal.phase(Role::Observer, Stage::Acquire)?;
    let b = match Session::acquire(Role::Observer, observer_password, &budget).await {
        Ok(s) => s,
        Err(e) => {
            let second = Capture::not_acquired(Engine::PostgreSql, Role::Observer, e);
            journal.snapshot(&second)?;
            journal.phase(Role::Dedicated, Stage::Close)?;
            first.finish(a.close(&budget).await);
            journal.snapshot(&first)?;
            return journal.finish(PairCapture::new(first, second));
        }
    };
    journal.phase(Role::Observer, Stage::Acquired)?;
    journal.phase(Role::Observer, Stage::Observe)?;
    // Dedicated owner remains alive through observer observation.
    let mut second = observe_capture(&b, Role::Observer, &budget).await;
    journal.snapshot(&second)?;
    journal.phase(Role::Dedicated, Stage::Close)?;
    first.finish(a.close(&budget).await);
    journal.snapshot(&first)?;
    journal.phase(Role::Observer, Stage::Close)?;
    second.finish(b.close(&budget).await);
    journal.snapshot(&second)?;
    journal.finish(PairCapture::new(first, second))
}
