//! Fixed local SQL Server fixture. No arbitrary destinations or SQL.
#![allow(dead_code)]
use crate::capture::{Budget, Capture, Failure, Metadata, Role};
use crate::persistence::operations::{attempt, AttemptState, Acquisition, Progress, SessionProgress};
use crate::persistence::journal::{Journal, Settlement, Stage};
use crate::persistence::supervision::{Cancellation, CaptureRun, OwnedCapture, OwnerSupervisor};
use std::io;
use crate::evidence::{Engine, Isolation, TransportDisposition, CLOSE_SECONDS};
use std::net::Ipv4Addr;
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};
pub(crate) const DATABASE: &str = "rquery_tx001_h03_ms";
const SESSION_QUERY: &str = "SELECT DB_NAME(), ORIGINAL_LOGIN(), CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128)), CAST(@@SPID AS int), CONVERT(varchar(33),s.login_time,126), CAST(s.transaction_isolation_level AS int), CAST(d.is_read_committed_snapshot_on AS int) FROM sys.dm_exec_sessions s JOIN sys.databases d ON d.database_id=DB_ID() WHERE s.session_id=@@SPID";
const TRANSPORT_QUERY: &str = "SELECT encrypt_option, CONVERT(varchar(33),connect_time,126) FROM sys.dm_exec_connections WHERE session_id=@@SPID";
type Client = tiberius::Client<Compat<TcpStream>>;

fn config(role: Role, password: &str) -> tiberius::Config {
    let mut c = tiberius::Config::new();
    c.host("localhost");
    c.port(1433);
    c.database(DATABASE);
    c.authentication(tiberius::AuthMethod::sql_server(role.login(), password));
    c.encryption(tiberius::EncryptionLevel::Required);
    c
}

async fn acquire(role: Role, password: &str, budget: &Budget, cancel: &Cancellation,
    progress: &mut SessionProgress) -> Acquisition<Client> {
    let cutoff = tokio::time::Instant::now() + budget.connect();
    let tcp = match attempt(&mut progress.tcp_connect, cutoff, Some(cancel), async {
        TcpStream::connect((Ipv4Addr::LOCALHOST, 1433)).await.map_err(|_| Failure::AcquireUnattributed)
    }).await.observation(Failure::ConnectDeadline) {
        Ok(Some(tcp)) => tcp,
        Ok(None) => return Acquisition::Cancelled,
        Err(e) => return Acquisition::Failed(e),
    };
    // A cancellation after TCP setup prevents the next driver handshake.
    Acquisition::from_driver(attempt(&mut progress.driver_connect, cutoff, Some(cancel), async {
        tiberius::Client::connect(config(role, password), tcp.compat_write()).await
            .map_err(|_| Failure::AcquireUnattributed)
    }).await)
}

async fn row(client: &mut Client, query: &'static str, budget: &Budget,
    cancel: &Cancellation, status: &mut AttemptState) -> Result<Option<tiberius::Row>, Failure> {
    attempt(status, tokio::time::Instant::now() + budget.query(), Some(cancel), async {
        client.simple_query(query).await.map_err(|_| Failure::MetadataUnavailable)?
            .into_row().await.map_err(|_| Failure::MetadataUnavailable)?
            .ok_or(Failure::MetadataUnavailable)
    }).await.observation(Failure::QueryDeadline)
}

fn text(row: &tiberius::Row, index: usize) -> Result<String, Failure> {
    row.try_get::<&str,_>(index).map_err(|_| Failure::InvalidMetadata)?
        .filter(|s| !s.is_empty()).map(str::to_owned).ok_or(Failure::InvalidMetadata)
}
fn integer(row: &tiberius::Row, index: usize) -> Result<i32, Failure> {
    row.try_get::<i32,_>(index).map_err(|_| Failure::InvalidMetadata)?
        .ok_or(Failure::InvalidMetadata)
}

async fn basic(client: &mut Client, budget: &Budget, cancel: &Cancellation,
    progress: &mut SessionProgress) -> Result<Option<Metadata>, Failure> {
    let Some(r) = row(client, SESSION_QUERY, budget, cancel, &mut progress.basic_observation).await?
        else { return Ok(None); };
    let rcsi = match integer(&r, 6)? { 0 => false, 1 => true, _ => return Err(Failure::InvalidMetadata) };
    Ok(Some(Metadata {
        database: text(&r, 0)?, login: text(&r, 1)?, version: text(&r, 2)?,
        process_id: u64::try_from(integer(&r, 3)?).map_err(|_| Failure::InvalidMetadata)?,
        lifetime: text(&r, 4)?, transport_lifetime: None,
        isolation: if integer(&r, 5)? == 2 { Isolation::ReadCommitted } else { Isolation::Other },
        encrypted: None, tls_version: None, tls_cipher: None, rcsi: Some(rcsi),
    }))
}

// Mandatory route: denied/unavailable DMV -> retain basic capture and BLOCK.
// No fallback, permission elevation, or encryption assertion from configuration.
async fn transport(client: &mut Client, budget: &Budget, m: &mut Metadata,
    cancel: &Cancellation, progress: &mut SessionProgress) -> Result<bool, Failure> {
    let Some(r) = row(client, TRANSPORT_QUERY, budget, cancel, &mut progress.transport_observation).await?
        else { return Ok(false); };
    let encrypted = text(&r, 0)?;
    let value = if encrypted.eq_ignore_ascii_case("TRUE") { true }
        else if encrypted.eq_ignore_ascii_case("FALSE") { false }
        else { return Err(Failure::InvalidMetadata); };
    let connection_time = text(&r, 1)?;
    m.transport_lifetime = Some(connection_time);
    m.encrypted = Some(value);
    Ok(true)
}

async fn observe_capture(client: &mut Client, result: &mut Capture, budget: &Budget,
    journal: &mut Journal, cancel: &Cancellation, progress: &mut SessionProgress) -> io::Result<()> {
    let role = result.role;
    match basic(client, budget, cancel, progress).await {
        Ok(Some(mut m)) => {
            // Record only the facts already known if persistence fails before
            // the mandatory transport query. Never invent a transport result.
            if let Err(error) = journal.basic_timed(role, &m).await {
                if m.database != DATABASE || m.login != role.login() { result.record(m, DATABASE); }
                else { result.metadata = Some(m); }
                return Err(error);
            }
            if cancel.requested() {
                if m.database != DATABASE || m.login != role.login() { result.record(m, DATABASE); }
                else { result.metadata = Some(m); }
                return Ok(());
            }
            let more = if m.database == DATABASE && m.login == role.login() {
                if let Err(error) = journal.phase_timed(role, Stage::Transport, 2 * CLOSE_SECONDS).await {
                    result.metadata = Some(m);
                    return Err(error);
                }
                if cancel.requested() { result.metadata = Some(m); return Ok(()); }
                transport(client, budget, &mut m, cancel, progress).await
            } else { Ok(true) };
            if matches!(more, Ok(false)) { result.metadata = Some(m); return Ok(()); }
            result.record(m, DATABASE);
            if let Err(e) = more {
                if result.failure == Some(Failure::MetadataUnavailable) { result.failure = Some(e); }
            }
        }
        Ok(None) => {},
        Err(e) => result.failure = Some(e),
    }
    Ok(())
}

async fn release(owner: Client, progress: &mut SessionProgress) -> TransportDisposition {
    drop(owner);
    progress.local_released = true;
    TransportDisposition::Unconfirmed
}

// The consumer owns a supervisor, not the resource-owning future.
pub(crate) fn start_capture(dedicated_password: String, observer_password: String,
    mut journal: Journal) -> OwnerSupervisor<OwnedCapture> {
    OwnerSupervisor::start(move |cancel| async move {
        let mut progress = Progress::default();
        let result = capture_pair(&dedicated_password, &observer_password, &mut journal, &cancel, &mut progress).await;
        progress.observe_owner_return(&cancel, &mut journal);
        let exceptional = crate::persistence::exceptional::persist(&journal, &result, &progress).await;
        OwnedCapture { journal, result, progress, exceptional }
    })
}

async fn capture_pair(dedicated_password: &str, observer_password: &str,
    journal: &mut Journal, cancel: &Cancellation, progress: &mut Progress) -> CaptureRun {
    let budget = journal.budget().unwrap_or_else(Budget::new);
    let mut a = None;
    let mut b = None;
    let mut first = Capture::not_acquired(Engine::SqlServer, Role::Dedicated, Failure::PeerUnavailable);
    let mut second = Capture::not_acquired(Engine::SqlServer, Role::Observer, Failure::PeerUnavailable);

    // Only this scope acquires or queries. Any journal failure exits it;
    // resources remain owned by the outer scope for explicit settlement.
    let work = async {
        if journal.budget().is_none() { return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "timed journal required")); }
        journal.require_new(Engine::SqlServer)?;
        if cancel.requested() { return Ok(()); }
        journal.phase_timed(Role::Dedicated, Stage::Acquire, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        match acquire(Role::Dedicated, dedicated_password, &budget, cancel, &mut progress.dedicated).await {
            Acquisition::Cancelled => return Ok(()),
            Acquisition::Acquired { owner, late } => {
                a = Some(owner);
                first = Capture::acquired(Engine::SqlServer, Role::Dedicated);
                if late {
                    first.failure = Some(Failure::ConnectDeadline);
                    // Record ownership before settlement. No observation or new acquisition.
                    journal.phase_timed(Role::Dedicated, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
                    return Ok(());
                }
            }
            Acquisition::Failed(error) => {
                first.failure = Some(error);
                journal.snapshot_timed(&first, 2 * CLOSE_SECONDS).await?;
                journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
                return Ok(());
            }
        }
        journal.phase_timed(Role::Dedicated, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
        journal.phase_timed(Role::Dedicated, Stage::Observe, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        observe_capture(a.as_mut().expect("owned session"), &mut first, &budget, journal, cancel, &mut progress.dedicated).await?;
        if cancel.requested() { return Ok(()); }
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
        match acquire(Role::Observer, observer_password, &budget, cancel, &mut progress.observer).await {
            Acquisition::Cancelled => return Ok(()),
            Acquisition::Acquired { owner, late } => {
                b = Some(owner);
                second = Capture::acquired(Engine::SqlServer, Role::Observer);
                if late {
                    second.failure = Some(Failure::ConnectDeadline);
                    // Record ownership before settlement. No observation or new acquisition.
                    journal.phase_timed(Role::Observer, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
                    return Ok(());
                }
            }
            Acquisition::Failed(error) => {
                second.failure = Some(error);
                journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
                return Ok(());
            }
        }
        journal.phase_timed(Role::Observer, Stage::Acquired, 2 * CLOSE_SECONDS).await?;
        journal.phase_timed(Role::Observer, Stage::Observe, 2 * CLOSE_SECONDS).await?;
        if cancel.requested() { return Ok(()); }
        observe_capture(b.as_mut().expect("owned session"), &mut second, &budget, journal, cancel, &mut progress.observer).await?;
        if cancel.requested() { return Ok(()); }
        journal.snapshot_timed(&second, 2 * CLOSE_SECONDS).await?;
        Ok(())
    }.await;

    // Preserve the first observed cause and separate journal error. A failed
    // checkpoint must not bypass either owned resource's close attempt.
    let mut settlement = Settlement::new(&first, &second, work);
    // A late returned owner is real local ownership, but the acquisition
    // missed its cutoff. Preserve disposition without an artificial terminal.
    let late_acquisition = progress.dedicated.driver_connect == crate::persistence::operations::AttemptState::ReturnedLateOk
        || progress.observer.driver_connect == crate::persistence::operations::AttemptState::ReturnedLateOk;
    if cancel.requested() || late_acquisition {
        journal.retire();
        settlement.close_cancelled_owned(a, &mut first, |owner| release(owner, &mut progress.dedicated)).await;
    } else {
        settlement.close_owned(journal, a, &mut first, |owner| release(owner, &mut progress.dedicated)).await;
    }
    if cancel.requested() || late_acquisition {
        journal.retire();
        settlement.close_cancelled_owned(b, &mut second, |owner| release(owner, &mut progress.observer)).await;
    } else {
        settlement.close_owned(journal, b, &mut second, |owner| release(owner, &mut progress.observer)).await;
    }
    if cancel.requested() {
        journal.retire();
        CaptureRun::Cancelled(settlement.cancelled(journal, &first, &second))
    } else if late_acquisition {
        journal.retire();
        CaptureRun::DeadlineInterrupted(settlement.cancelled(journal, &first, &second))
    } else {
        CaptureRun::Finished(settlement.finish_traced(journal, first, second, &mut progress.terminal).await)
    }
}
