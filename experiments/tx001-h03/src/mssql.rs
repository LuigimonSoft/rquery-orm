//! Fixed local SQL Server fixture. No arbitrary destinations or SQL.
#![allow(dead_code)]
use crate::capture::{bounded, Budget, Capture, Failure, Metadata, PairCapture, Role};
use crate::persistence::journal::{Journal, Stage};
use std::io;
use crate::evidence::{Engine, Isolation, TransportDisposition};
use std::net::Ipv4Addr;
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};
const DATABASE: &str = "rquery_tx001_h03_ms";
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

async fn acquire(role: Role, password: &str, budget: &Budget) -> Result<Client, Failure> {
    bounded(budget.connect(), Failure::ConnectDeadline, async {
        let tcp = TcpStream::connect((Ipv4Addr::LOCALHOST, 1433)).await
            .map_err(|_| Failure::AcquireUnattributed)?;
        tiberius::Client::connect(config(role, password), tcp.compat_write()).await
            .map_err(|_| Failure::AcquireUnattributed)
    }).await?
}

async fn row(client: &mut Client, query: &'static str, budget: &Budget) -> Result<tiberius::Row, Failure> {
    bounded(budget.query(), Failure::QueryDeadline, async {
        client.simple_query(query).await.map_err(|_| Failure::MetadataUnavailable)?
            .into_row().await.map_err(|_| Failure::MetadataUnavailable)?
            .ok_or(Failure::MetadataUnavailable)
    }).await?
}

fn text(row: &tiberius::Row, index: usize) -> Result<String, Failure> {
    row.try_get::<&str,_>(index).map_err(|_| Failure::InvalidMetadata)?
        .filter(|s| !s.is_empty()).map(str::to_owned).ok_or(Failure::InvalidMetadata)
}
fn integer(row: &tiberius::Row, index: usize) -> Result<i32, Failure> {
    row.try_get::<i32,_>(index).map_err(|_| Failure::InvalidMetadata)?
        .ok_or(Failure::InvalidMetadata)
}

async fn basic(client: &mut Client, budget: &Budget) -> Result<Metadata, Failure> {
    let r = row(client, SESSION_QUERY, budget).await?;
    let rcsi = match integer(&r, 6)? { 0 => false, 1 => true, _ => return Err(Failure::InvalidMetadata) };
    Ok(Metadata {
        database: text(&r, 0)?, login: text(&r, 1)?, version: text(&r, 2)?,
        process_id: u64::try_from(integer(&r, 3)?).map_err(|_| Failure::InvalidMetadata)?,
        lifetime: text(&r, 4)?,
        isolation: if integer(&r, 5)? == 2 { Isolation::ReadCommitted } else { Isolation::Other },
        encrypted: None, tls_version: None, tls_cipher: None, rcsi: Some(rcsi),
    })
}

// Mandatory route: denied/unavailable DMV -> retain basic capture and BLOCK.
// No fallback, permission elevation, or encryption assertion from configuration.
async fn transport(client: &mut Client, budget: &Budget, m: &mut Metadata) -> Result<(), Failure> {
    let r = row(client, TRANSPORT_QUERY, budget).await?;
    let encrypted = text(&r, 0)?;
    let value = if encrypted.eq_ignore_ascii_case("TRUE") { true }
        else if encrypted.eq_ignore_ascii_case("FALSE") { false }
        else { return Err(Failure::InvalidMetadata); };
    let connection_time = text(&r, 1)?;
    m.lifetime.push('|');
    m.lifetime.push_str(&connection_time);
    m.encrypted = Some(value);
    Ok(())
}

async fn observe_capture(client: &mut Client, role: Role, budget: &Budget, journal: &mut Journal) -> io::Result<Capture> {
    let mut result = Capture::acquired(Engine::SqlServer, role);
    match basic(client, budget).await {
        Ok(mut m) => {
            journal.basic(role, &m)?;
            // Do not continue on an unexpected logical database or login.
            let more = if m.database == DATABASE && m.login == role.login() {
                journal.phase(role, Stage::Transport)?;
                transport(client, budget, &mut m).await
            } else { Ok(()) };
            result.record(m, DATABASE);
            if let Err(e) = more {
                if result.failure == Some(Failure::MetadataUnavailable) { result.failure = Some(e); }
            }
        }
        Err(e) => result.failure = Some(e),
    }
    Ok(result)
}

pub(crate) async fn capture_pair(dedicated_password: &str, observer_password: &str,
    journal: &mut Journal) -> io::Result<PairCapture> {
    journal.require_new(Engine::SqlServer)?;
    let budget = Budget::new();
    journal.phase(Role::Dedicated, Stage::Acquire)?;
    let mut a = match acquire(Role::Dedicated, dedicated_password, &budget).await {
        Ok(s) => s,
        Err(e) => {
            let first = Capture::not_acquired(Engine::SqlServer, Role::Dedicated, e);
            let second = Capture::not_acquired(Engine::SqlServer, Role::Observer, Failure::PeerUnavailable);
            journal.snapshot(&first)?;
            journal.snapshot(&second)?;
            return journal.finish(PairCapture::new(first, second));
        }
    };
    journal.phase(Role::Dedicated, Stage::Acquired)?;
    journal.phase(Role::Dedicated, Stage::Observe)?;
    let mut first = observe_capture(&mut a, Role::Dedicated, &budget, journal).await?;
    journal.snapshot(&first)?;
    // Preserve F05: no observer acquisition after a detected mandatory failure.
    if first.failure.is_some() {
        let second = Capture::not_acquired(Engine::SqlServer, Role::Observer, Failure::PeerUnavailable);
        journal.snapshot(&second)?;
        journal.phase(Role::Dedicated, Stage::Close)?;
        drop(a);
    first.finish(TransportDisposition::Unconfirmed);
        journal.snapshot(&first)?;
        return journal.finish(PairCapture::new(first, second));
    }
    journal.phase(Role::Observer, Stage::Acquire)?;
    let mut b = match acquire(Role::Observer, observer_password, &budget).await {
        Ok(s) => s,
        Err(e) => {
            let second = Capture::not_acquired(Engine::SqlServer, Role::Observer, e);
            journal.snapshot(&second)?;
            journal.phase(Role::Dedicated, Stage::Close)?;
            drop(a);
            first.finish(TransportDisposition::Unconfirmed);
            journal.snapshot(&first)?;
            return journal.finish(PairCapture::new(first, second));
        }
    };
    journal.phase(Role::Observer, Stage::Acquired)?;
    journal.phase(Role::Observer, Stage::Observe)?;
    // Dedicated owner remains alive through observer observation.
    let mut second = observe_capture(&mut b, Role::Observer, &budget, journal).await?;
    journal.snapshot(&second)?;
    journal.phase(Role::Dedicated, Stage::Close)?;
    drop(a);
        first.finish(TransportDisposition::Unconfirmed);
    journal.snapshot(&first)?;
    journal.phase(Role::Observer, Stage::Close)?;
    drop(b);
    second.finish(TransportDisposition::Unconfirmed);
    journal.snapshot(&second)?;
    journal.finish(PairCapture::new(first, second))
}
