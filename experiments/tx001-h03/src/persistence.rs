//! H03 canonical, redacted evidence persistence. Offline only.
#![allow(dead_code)]
use crate::capture::{Capture, Failure, PairCapture, Role};
use crate::evidence::{self, Control, ControlRecord, Digest, Engine, EvidenceRef, Fixture,
    Isolation, LocalDisposition, Observed, ReviewReadiness, Session, SessionIdentity,
    TransportDisposition};
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::cell::Cell;
use tokio::time::Instant;

#[path = "journal.rs"]
pub(crate) mod journal;

#[path = "custody.rs"]
pub(crate) mod custody;

#[path = "acceptance.rs"]
pub(crate) mod acceptance;

#[path = "supervision.rs"]
pub(crate) mod supervision;

#[path = "operations.rs"]
pub(crate) mod operations;

#[path = "exceptional.rs"]
pub(crate) mod exceptional;

const DATA: &str = "capture.v2";
const MANIFEST: &str = "manifest.v2";
const MAX_FILE: usize = 64 * 1024;
// v2 separates stable session time from SQL Server transport time.
// v1 evidence is not silently reinterpreted as v2.
const KEYS: [&str; 19] = ["failure", "ordinary-role", "ordinary-permissions", "fixture-binding",
    "version", "tls-destination", "certificate-profile", "tls-chain", "tls-name",
    "effective-encryption", "database", "session-identity", "isolation", "rcsi",
    "local-release", "transport-close", "tls-protocol-digest", "tls-cipher-digest",
    "transport-lifetime-digest"];

// Only a dedicated blocking worker installs this deadline; offline readers
// and legacy synthetic tests retain their original synchronous API. The
// checks do not interrupt a syscall or child already in progress.
thread_local! { static WORK_DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) }; }
fn expired() -> io::Error { io::Error::new(io::ErrorKind::TimedOut, "H03 persistence deadline") }
fn check_worker_deadline() -> io::Result<()> {
    WORK_DEADLINE.with(|slot| match slot.get() {
        Some(end) if Instant::now() >= end => Err(expired()),
        _ => Ok(()),
    })
}
fn with_worker_deadline<T>(deadline: Instant, work: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    struct Restore(Option<Instant>);
    impl Drop for Restore { fn drop(&mut self) { WORK_DEADLINE.with(|slot| slot.set(self.0)); } }
    let _restore = Restore(WORK_DEADLINE.with(|slot| slot.replace(Some(deadline))));
    check_worker_deadline()?;
    let value = work()?;
    check_worker_deadline()?;
    Ok(value)
}

fn invalid() -> io::Error { io::Error::new(io::ErrorKind::InvalidData, "invalid H03 evidence") }

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes { write!(&mut out, "{byte:02x}").expect("String write"); }
    out
}
fn parse_digest(s: &str) -> io::Result<Digest> {
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(invalid());
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2*i..2*i+2], 16).map_err(|_| invalid())?;
    }
    Ok(Digest(bytes))
}

// Use the platform's established SHA-256 implementation; no new crate or
// lockfile change. Linux preparation environment only, no shell or PATH lookup.
fn sha256(bytes: &[u8]) -> io::Result<Digest> {
    check_worker_deadline()?;
    if bytes.len() > MAX_FILE { return Err(invalid()); }
    let mut child = Command::new("/usr/bin/sha256sum")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let result = check_worker_deadline().and_then(|_| child.stdin.take().ok_or_else(invalid))
        .and_then(|mut input| input.write_all(bytes)).and_then(|_| check_worker_deadline());
    if let Err(e) = result { let _ = child.kill(); let _ = child.wait(); return Err(e); }
    let out = child.wait_with_output()?;
    check_worker_deadline()?;
    if !out.status.success() { return Err(invalid()); }
    let line = std::str::from_utf8(&out.stdout).map_err(|_| invalid())?;
    parse_digest(line.strip_suffix("  -\n").ok_or_else(invalid)?)
}

fn engine(e: Engine) -> &'static str {
    match e { Engine::PostgreSql => "postgresql", Engine::SqlServer => "sqlserver" }
}
fn role(r: Role) -> &'static str {
    match r { Role::Dedicated => "dedicated", Role::Observer => "observer" }
}
fn failure(f: Failure) -> &'static str {
    match f {
        Failure::ConnectDeadline => "connect-deadline",
        Failure::AcquireUnattributed => "acquire-unattributed",
        Failure::QueryDeadline => "query-deadline",
        Failure::MetadataUnavailable => "metadata-unavailable",
        Failure::InvalidMetadata => "invalid-metadata",
        Failure::WrongDatabase => "wrong-database",
        Failure::WrongRole => "wrong-role",
        Failure::PreconditionFailed => "precondition-failed",
        Failure::CloseUnconfirmed => "close-unconfirmed",
        Failure::PeerUnavailable => "peer-unavailable",
    }
}
fn boolean(v: bool) -> String { if v { "true" } else { "false" }.into() }
fn isolation(v: Isolation) -> String {
    match v { Isolation::ReadCommitted => "read-committed", Isolation::Other => "other" }.into()
}
fn local(v: LocalDisposition) -> String {
    match v { LocalDisposition::Released => "released", LocalDisposition::Unconfirmed => "unconfirmed" }.into()
}
fn transport(v: TransportDisposition) -> String {
    match v { TransportDisposition::ClosedObserved => "closed-observed", TransportDisposition::Unconfirmed => "unconfirmed" }.into()
}

// One line per observation. Field names and values are fixed tokens, numeric
// values, or hex digests; never include raw database strings or driver errors.
#[derive(Clone, Copy)]
enum Slot<T> { Present(T, u64), Missing, NotRun }
impl<T: Copy> Slot<T> {
    fn bind(self, run: Digest, engine: Engine, file: Digest) -> Observed<T> {
        match self {
            Self::Present(value, sequence) => Observed::Recorded { value, evidence: EvidenceRef { run, engine, file, sequence } },
            Self::Missing => Observed::Unavailable,
            Self::NotRun => Observed::NotRun,
        }
    }
}

struct Encoder { text: String, sequence: u64 }
impl Encoder {
    fn line(&mut self, role: &'static str, field: &'static str, value: &str) -> u64 {
        self.sequence += 1;
        writeln!(&mut self.text, "{}\t{}\t{}\t{}", self.sequence, role, field, value).expect("String write");
        self.sequence
    }
    fn field<T: Copy>(&mut self, role: &'static str, field: &'static str, value: Option<T>,
        not_run: bool, encode: impl FnOnce(T) -> String) -> Slot<T> {
        match value {
            Some(v) => Slot::Present(v, self.line(role, field, &encode(v))),
            None => { self.line(role, field, if not_run { "not-run" } else { "unavailable" });
                if not_run { Slot::NotRun } else { Slot::Missing } }
        }
    }
}

struct Draft {
    role: Slot<Digest>, version: Slot<Digest>, encrypted: Slot<bool>, database: Slot<Digest>,
    identity: Slot<SessionIdentity>, isolation: Slot<Isolation>, rcsi: Slot<bool>,
    local: Slot<LocalDisposition>, transport: Slot<TransportDisposition>,
    tls_protocol: Slot<Digest>, tls_cipher: Slot<Digest>, transport_lifetime: Slot<Digest>,
}
impl Draft {
    fn bind(self, run: Digest, engine: Engine, file: Digest) -> Session {
        Session {
            role: self.role.bind(run, engine, file),
            ordinary_permissions: Observed::Unavailable,
            fixture_binding: Observed::Unavailable,
            server_version: self.version.bind(run, engine, file),
            tls_destination: Observed::Unavailable,
            certificate_profile: Observed::Unavailable,
            tls_chain_validated: Observed::Unavailable,
            tls_name_validated: Observed::Unavailable,
            transport_encrypted: self.encrypted.bind(run, engine, file),
            database: self.database.bind(run, engine, file),
            identity: self.identity.bind(run, engine, file),
            isolation: self.isolation.bind(run, engine, file),
            rcsi: self.rcsi.bind(run, engine, file),
            local: self.local.bind(run, engine, file),
            transport: self.transport.bind(run, engine, file),
            tls_protocol_digest: self.tls_protocol.bind(run, engine, file),
            tls_cipher_digest: self.tls_cipher.bind(run, engine, file),
            transport_lifetime_digest: self.transport_lifetime.bind(run, engine, file),
        }
    }
}

fn hash_text(value: Option<&str>) -> io::Result<Option<Digest>> {
    value.map(|v| sha256(v.as_bytes())).transpose()
}
fn digest_text(d: Digest) -> String { hex(&d.0) }

fn encode_capture(enc: &mut Encoder, capture: &Capture) -> io::Result<Draft> {
    encode_observation(enc, capture, capture.metadata.as_ref())
}

fn encode_observation(enc: &mut Encoder, capture: &Capture, m: Option<&crate::capture::Metadata>) -> io::Result<Draft> {
    let r = role(capture.role);
    let skipped = m.is_none() && capture.failure == Some(Failure::PeerUnavailable) && capture.local.is_none();
    let role_digest = hash_text(m.map(|m| m.login.as_str()))?;
    let version = hash_text(m.map(|m| m.version.as_str()))?;
    let database = hash_text(m.map(|m| m.database.as_str()))?;
    let identity = match m {
        Some(m) => Some(SessionIdentity { process_id: m.process_id, lifetime: sha256(m.lifetime.as_bytes())? }),
        None => None,
    };
    let tls_version = hash_text(m.and_then(|m| m.tls_version.as_deref()))?;
    let tls_cipher = hash_text(m.and_then(|m| m.tls_cipher.as_deref()))?;
    let transport_lifetime = hash_text(m.and_then(|m| m.transport_lifetime.as_deref()))?;

    enc.line(r, "failure", capture.failure.map(failure).unwrap_or("none-recorded"));
    // Match the existing validator's canonical observation order.
    let role = enc.field(r, "ordinary-role", role_digest, skipped, digest_text);
    enc.line(r, "ordinary-permissions", "unavailable");
    enc.line(r, "fixture-binding", "unavailable");
    let version = enc.field(r, "version", version, skipped, digest_text);
    for field in ["tls-destination", "certificate-profile", "tls-chain", "tls-name"] {
        enc.line(r, field, "unavailable");
    }
    let encrypted = enc.field(r, "effective-encryption", m.and_then(|m| m.encrypted), skipped, boolean);
    let database = enc.field(r, "database", database, skipped, digest_text);
    let identity = enc.field(r, "session-identity", identity, skipped,
        |id| format!("{}:{}", id.process_id, hex(&id.lifetime.0)));
    let isolation = enc.field(r, "isolation", m.map(|m| m.isolation), skipped, isolation);
    let rcsi = enc.field(r, "rcsi", m.and_then(|m| m.rcsi),
        skipped || capture.engine == Engine::PostgreSql, boolean);
    let local = enc.field(r, "local-release", capture.local, skipped, local);
    let transport = enc.field(r, "transport-close", capture.transport, skipped, transport);
    let tls_protocol = enc.field(r, "tls-protocol-digest", tls_version, skipped, digest_text);
    let tls_cipher = enc.field(r, "tls-cipher-digest", tls_cipher, skipped, digest_text);
    let transport_lifetime = enc.field(r, "transport-lifetime-digest", transport_lifetime,
        skipped || capture.engine == Engine::PostgreSql, digest_text);
    Ok(Draft { role, version, encrypted, database, identity, isolation, rcsi, local, transport,
        tls_protocol, tls_cipher, transport_lifetime })
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
    check_worker_deadline()?;
    let mut file = options.open(path)?;
    check_worker_deadline()?;
    file.write_all(bytes)?;
    check_worker_deadline()?;
    file.sync_all()?;
    check_worker_deadline()
}
fn read_bounded(path: &Path) -> io::Result<Vec<u8>> {
    check_worker_deadline()?;
    let mut data = Vec::new();
    let file = File::open(path)?;
    check_worker_deadline()?;
    file.take((MAX_FILE + 1) as u64).read_to_end(&mut data)?;
    check_worker_deadline()?;
    if data.len() > MAX_FILE { return Err(invalid()); }
    Ok(data)
}

pub(crate) struct Persisted {
    directory: PathBuf,
    data_digest: Digest,
    manifest_digest: Digest,
    // No cached observations: subsequent consumers decode verified storage.
    fixture: Fixture,
}
impl Persisted {
    pub(crate) fn digests(&self) -> (Digest, Digest) { (self.data_digest, self.manifest_digest) }

    // Recheck content and manifest against the independently retained digests.
    // Digests assert byte integrity, NOT the origin or truth of observations.
    pub(crate) fn verify(&self) -> io::Result<()> {
        let digest = verify_archive(&self.directory, &self.fixture, self.manifest_digest)?;
        if digest != self.data_digest { return Err(invalid()); }
        Ok(())
    }

    pub(crate) fn assess(&self) -> io::Result<ReviewReadiness> {
        let restored = self.reconstruct()?;
        let controls = [Control::UntrustedChain, Control::WrongServerName,
            Control::RequiredTlsUnavailable, Control::WrongDatabase, Control::MandatoryMetadataDenied]
            .map(|control| ControlRecord { control, rejection: Observed::NotRun,
                comparable_positive_baseline: Observed::NotRun, no_application_work: Observed::NotRun });
        Ok(evidence::assess(&self.fixture, &restored.dedicated.session, &restored.observer.session, &controls))
    }

    pub(crate) fn reconstruct(&self) -> io::Result<ReconstructedArchive> {
        let restored = reconstruct_archive(&self.directory, &self.fixture, self.manifest_digest)?;
        if restored.data_digest != self.data_digest { return Err(invalid()); }
        Ok(restored)
    }

    pub(crate) fn sessions(&self) -> io::Result<(Session, Session)> {
        let restored = self.reconstruct()?;
        Ok((restored.dedicated.session, restored.observer.session))
    }
}

fn manifest_bytes(f: &Fixture, data: Digest, len: usize) -> String {
    // These are declared provenance values. No claims of attestation.
    format!("h03-manifest-v2\nrun={}\nengine={}\ncandidate={}\nlock={}\nprotocol={}\nimage={}\ninstance={}\nversion={}\ntls-destination={}\ncertificate-profile={}\ndatabase={}\nsetup-role={}\ndedicated-role={}\nobserver-role={}\nfile={}\nbytes={}\nsha256={}\n",
        hex(&f.run.0), engine(f.engine), hex(&f.candidate_sha), hex(&f.lockfile.0),
        hex(&f.protocol.0), hex(&f.image.0), hex(&f.instance.0), hex(&f.version.0),
        hex(&f.tls_destination.0), hex(&f.certificate_profile.0), hex(&f.database.0),
        hex(&f.setup_role.0), hex(&f.dedicated_role.0), hex(&f.observer_role.0), DATA, len, hex(&data.0))
}

// Caller supplies a trusted, private parent directory and a new child path.
// No directory reuse or overwrites. A missing manifest or write error is
// incomplete evidence; no references are returned. The incomplete directory
// remains available for diagnosis, never a successful dossier.
pub(crate) fn persist_pair(directory: &Path, fixture: &Fixture, pair: &PairCapture) -> io::Result<Persisted> {
    if pair.dedicated.engine != fixture.engine || pair.observer.engine != fixture.engine
        || pair.dedicated.role != Role::Dedicated || pair.observer.role != Role::Observer
        || fixture.run.0 == [0; 32] || fixture.candidate_sha == [0; 20] {
        return Err(invalid());
    }
    let mut enc = Encoder { text: format!("h03-capture-v2\nrun={}\nengine={}\n",
        hex(&fixture.run.0), engine(fixture.engine)), sequence: 0 };
    let dedicated = encode_capture(&mut enc, &pair.dedicated)?;
    let observer = encode_capture(&mut enc, &pair.observer)?;
    let _ = enc.field("pair", "distinct-ids", pair.distinct_ids, false, boolean);
    let data = enc.text.into_bytes();
    let data_digest = sha256(&data)?;
    let manifest = manifest_bytes(fixture, data_digest, data.len());
    let manifest_digest = sha256(manifest.as_bytes())?;
    let mut builder = DirBuilder::new();
    #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; builder.mode(0o700); }
    builder.create(directory)?;
    write_new(&directory.join(DATA), &data)?;
    write_new(&directory.join(MANIFEST), manifest.as_bytes())?;
    #[cfg(unix)] {
        File::open(directory)?.sync_all()?;
        let parent = directory.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        File::open(parent)?.sync_all()?;
    }
    let saved = Persisted { directory: directory.to_owned(), fixture: *fixture,
        data_digest, manifest_digest };
    // Compare the independent reader with the transient writer view. Neither
    // the writer view nor the original pair is retained by Persisted.
    let restored = saved.reconstruct()?;
    if restored.dedicated.session != dedicated.bind(fixture.run, fixture.engine, data_digest)
        || restored.observer.session != observer.bind(fixture.run, fixture.engine, data_digest)
        || recorded_value(restored.dedicated.failure) != Some(pair.dedicated.failure)
        || recorded_value(restored.observer.failure) != Some(pair.observer.failure)
        || recorded_value(restored.distinct_ids) != pair.distinct_ids {
        return Err(invalid());
    }
    Ok(saved)
}

// Offline verifier usable by an independent reader retaining the expected
// manifest digest externally. Also checks framing and monotonic sequences.
pub(crate) fn verify_archive(directory: &Path, fixture: &Fixture, expected_manifest: Digest) -> io::Result<Digest> {
    Ok(read_verified_archive(directory, fixture, expected_manifest)?.0)
}

// Return the exact verified bytes, rather than re-reading unverified contents
// during typed reconstruction. The trusted private directory assumption remains.
fn read_verified_archive(directory: &Path, fixture: &Fixture, expected_manifest: Digest) -> io::Result<(Digest, Vec<u8>)> {
    let data = read_bounded(&directory.join(DATA))?;
    let manifest = read_bounded(&directory.join(MANIFEST))?;
    let data_digest = sha256(&data)?;
    if sha256(&manifest)? != expected_manifest
        || manifest != manifest_bytes(fixture, data_digest, data.len()).as_bytes() {
        return Err(invalid());
    }
    let header = format!("h03-capture-v2\nrun={}\nengine={}\n", hex(&fixture.run.0), engine(fixture.engine));
    let content = std::str::from_utf8(&data).map_err(|_| invalid())?;
    if content.contains('\r') { return Err(invalid()); }
    let records = content.strip_prefix(&header).ok_or_else(invalid)?;
    if records.is_empty() || !records.ends_with('\n') { return Err(invalid()); }
    let keys = KEYS;
    let mut expected = Vec::new();
    for role in ["dedicated", "observer"] { for key in keys { expected.push((role, key)); } }
    expected.push(("pair", "distinct-ids"));
    if records.lines().count() != expected.len() { return Err(invalid()); }
    for (i, (line, (role, key))) in records.lines().zip(expected).enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 4 || fields[0] != (i + 1).to_string()
            || fields[1] != role || fields[2] != key || !valid_value(key, fields[3]) { return Err(invalid()); }
    }
    Ok((data_digest, data))
}

fn valid_value(key: &str, value: &str) -> bool {
    if key == "failure" {
        return matches!(value, "none-recorded" | "connect-deadline" | "acquire-unattributed" |
            "query-deadline" | "metadata-unavailable" | "invalid-metadata" | "wrong-database" |
            "wrong-role" | "precondition-failed" | "close-unconfirmed" | "peer-unavailable");
    }
    if matches!(key, "ordinary-permissions" | "fixture-binding" | "tls-destination" |
        "certificate-profile" | "tls-chain" | "tls-name") { return value == "unavailable"; }
    if matches!(value, "unavailable" | "not-run") { return true; }
    match key {
        "effective-encryption" | "rcsi" | "distinct-ids" => matches!(value, "true" | "false"),
        "isolation" => matches!(value, "read-committed" | "other"),
        "local-release" => matches!(value, "released" | "unconfirmed"),
        "transport-close" => matches!(value, "closed-observed" | "unconfirmed"),
        "session-identity" => value.split_once(':').is_some_and(|(pid, digest)|
            pid.parse::<u64>().is_ok_and(|n| n.to_string() == pid) && parse_digest(digest).is_ok()),
        "ordinary-role" | "version" | "database" | "tls-protocol-digest" | "tls-cipher-digest" | "transport-lifetime-digest" =>
            parse_digest(value).is_ok(),
        _ => false,
    }
}


 // A typed offline view of verified canonical observations, not a runtime
 // attestation. "none-recorded" is a recorded absence of a failure token,
 // not proof of successful capture. Unknown/not-run states stay distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReconstructedSession {
    pub session: Session,
    pub failure: Observed<Option<Failure>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReconstructedArchive {
    pub data_digest: Digest,
    pub manifest_digest: Digest,
    pub fixture: Fixture,
    pub dedicated: ReconstructedSession,
    pub observer: ReconstructedSession,
    pub distinct_ids: Observed<bool>,
}

fn recorded_value<T: Copy>(item: Observed<T>) -> Option<T> {
    match item { Observed::Recorded { value, .. } => Some(value), _ => None }
}
fn decode_bool(s: &str) -> io::Result<bool> {
    match s { "true" => Ok(true), "false" => Ok(false), _ => Err(invalid()) }
}
fn decode_identity(s: &str) -> io::Result<SessionIdentity> {
    let (pid, lifetime) = s.split_once(':').ok_or_else(invalid)?;
    let process_id = pid.parse::<u64>().map_err(|_| invalid())?;
    if process_id.to_string() != pid { return Err(invalid()); }
    Ok(SessionIdentity { process_id, lifetime: parse_digest(lifetime)? })
}
fn decode_isolation(s: &str) -> io::Result<Isolation> {
    match s { "read-committed" => Ok(Isolation::ReadCommitted), "other" => Ok(Isolation::Other), _ => Err(invalid()) }
}
fn decode_local(s: &str) -> io::Result<LocalDisposition> {
    match s { "released" => Ok(LocalDisposition::Released), "unconfirmed" => Ok(LocalDisposition::Unconfirmed), _ => Err(invalid()) }
}
fn decode_transport(s: &str) -> io::Result<TransportDisposition> {
    match s { "closed-observed" => Ok(TransportDisposition::ClosedObserved), "unconfirmed" => Ok(TransportDisposition::Unconfirmed), _ => Err(invalid()) }
}
fn decode_failure(s: &str) -> io::Result<Option<Failure>> {
    Ok(Some(match s {
        "none-recorded" => return Ok(None),
        "connect-deadline" => Failure::ConnectDeadline,
        "acquire-unattributed" => Failure::AcquireUnattributed,
        "query-deadline" => Failure::QueryDeadline,
        "metadata-unavailable" => Failure::MetadataUnavailable,
        "invalid-metadata" => Failure::InvalidMetadata,
        "wrong-database" => Failure::WrongDatabase,
        "wrong-role" => Failure::WrongRole,
        "precondition-failed" => Failure::PreconditionFailed,
        "close-unconfirmed" => Failure::CloseUnconfirmed,
        "peer-unavailable" => Failure::PeerUnavailable,
        _ => return Err(invalid()),
    }))
}

struct ArchiveReader<'a> {
    // These lines come only from one fully verified immutable byte buffer.
    records: Vec<&'a str>,
    fixture: &'a Fixture,
    digest: Digest,
}
impl ArchiveReader<'_> {
    fn read<T: Copy>(&self, index: usize, role: &str, field: &str,
        parse: impl FnOnce(&str) -> io::Result<T>) -> io::Result<Observed<T>> {
        let line = self.records.get(index).ok_or_else(invalid)?;
        let mut parts = line.split('\t');
        let sequence = u64::try_from(index + 1).map_err(|_| invalid())?;
        if parts.next() != Some(sequence.to_string().as_str())
            || parts.next() != Some(role) || parts.next() != Some(field) { return Err(invalid()); }
        let value = parts.next().ok_or_else(invalid)?;
        if parts.next().is_some() || !valid_value(field, value) { return Err(invalid()); }
        match value {
            "unavailable" => Ok(Observed::Unavailable),
            "not-run" => Ok(Observed::NotRun),
            _ => Ok(Observed::Recorded { value: parse(value)?, evidence: EvidenceRef {
                run: self.fixture.run, engine: self.fixture.engine, file: self.digest, sequence,
            } }),
        }
    }
    fn session(&self, offset: usize, r: &str) -> io::Result<ReconstructedSession> {
        // Keep canonical order and exact field names explicit; each reference
        // is obtained from a record, never from a caller's in-memory claims.
        Ok(ReconstructedSession {
            failure: self.read(offset,r,"failure",decode_failure)?,
            session: Session {
                role: self.read(offset+1,r,"ordinary-role",parse_digest)?,
                ordinary_permissions: self.read(offset+2,r,"ordinary-permissions",decode_bool)?,
                fixture_binding: self.read(offset+3,r,"fixture-binding",parse_digest)?,
                server_version: self.read(offset+4,r,"version",parse_digest)?,
                tls_destination: self.read(offset+5,r,"tls-destination",parse_digest)?,
                certificate_profile: self.read(offset+6,r,"certificate-profile",parse_digest)?,
                tls_chain_validated: self.read(offset+7,r,"tls-chain",decode_bool)?,
                tls_name_validated: self.read(offset+8,r,"tls-name",decode_bool)?,
                transport_encrypted: self.read(offset+9,r,"effective-encryption",decode_bool)?,
                database: self.read(offset+10,r,"database",parse_digest)?,
                identity: self.read(offset+11,r,"session-identity",decode_identity)?,
                isolation: self.read(offset+12,r,"isolation",decode_isolation)?,
                rcsi: self.read(offset+13,r,"rcsi",decode_bool)?,
                local: self.read(offset+14,r,"local-release",decode_local)?,
                transport: self.read(offset+15,r,"transport-close",decode_transport)?,
                tls_protocol_digest: self.read(offset+16,r,"tls-protocol-digest",parse_digest)?,
                tls_cipher_digest: self.read(offset+17,r,"tls-cipher-digest",parse_digest)?,
                transport_lifetime_digest: self.read(offset+18,r,"transport-lifetime-digest",parse_digest)?,
            },
        })
    }
}

// Independent reader needs only an archive directory, the expected declaration
// and a separately supplied manifest digest. It never needs a PairCapture,
// Draft, Persisted or runtime connection. The caller's expected digest is
// not evidence that independent custody actually took place.
pub(crate) fn reconstruct_archive(directory: &Path, fixture: &Fixture,
    expected_manifest: Digest) -> io::Result<ReconstructedArchive> {
    let (digest, data) = read_verified_archive(directory, fixture, expected_manifest)?;
    let text = std::str::from_utf8(&data).map_err(|_| invalid())?;
    let reader = ArchiveReader { records: text.lines().skip(3).collect(), fixture, digest };
    Ok(ReconstructedArchive {
        data_digest: digest, manifest_digest: expected_manifest, fixture: *fixture,
        dedicated: reader.session(0,"dedicated")?,
        observer: reader.session(KEYS.len(),"observer")?,
        distinct_ids: reader.read(2*KEYS.len(),"pair","distinct-ids",decode_bool)?,
    })
}

// Resolve one reference against the verified canonical record. The caller
// supplies the expected role, field and canonical value, not a free-form query.
pub(crate) fn verify_reference(directory: &Path, fixture: &Fixture, expected_manifest: Digest,
    reference: EvidenceRef, role_label: &str, field: &str, value: &str) -> io::Result<()> {
    if reference.run != fixture.run || reference.engine != fixture.engine || reference.sequence == 0
        || !valid_value(field, value) { return Err(invalid()); }
    let (digest, data) = read_verified_archive(directory, fixture, expected_manifest)?;
    if digest != reference.file { return Err(invalid()); }
    let text = std::str::from_utf8(&data).map_err(|_| invalid())?;
    let index = usize::try_from(reference.sequence - 1).map_err(|_| invalid())?;
    let record = text.lines().skip(3).nth(index).ok_or_else(invalid)?;
    if record != format!("{}\t{}\t{}\t{}", reference.sequence, role_label, field, value) {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod offline_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("h03-synthetic-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            let mut b = DirBuilder::new();
            #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; b.mode(0o700); }
            b.create(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    fn fixture() -> Fixture {
        Fixture { run: Digest([1;32]), engine: Engine::PostgreSql, image: Digest([2;32]),
            instance: Digest([3;32]), candidate_sha: [4;20], lockfile: Digest([5;32]),
            protocol: Digest([6;32]), version: Digest([7;32]), tls_destination: Digest([8;32]),
            certificate_profile: Digest([9;32]), database: Digest([10;32]), setup_role: Digest([11;32]),
            dedicated_role: Digest([12;32]), observer_role: Digest([13;32]) }
    }
    fn pair() -> PairCapture {
        let mut a = Capture::acquired(Engine::PostgreSql, Role::Dedicated);
        a.failure = Some(Failure::MetadataUnavailable);
        a.finish(TransportDisposition::Unconfirmed);
        PairCapture::new(a, Capture::not_acquired(Engine::PostgreSql, Role::Observer, Failure::PeerUnavailable))
    }
    #[test]
    fn known_sha256() {
        assert_eq!(hex(&sha256(b"abc").unwrap().0), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn deterministic_partial_and_blocked() {
        let t = Temp::new(); let f = fixture(); let p = pair();
        let a = persist_pair(&t.0.join("a"), &f, &p).unwrap();
        let b = persist_pair(&t.0.join("b"), &f, &p).unwrap();
        assert_eq!(a.digests(), b.digests());
        assert!(matches!(a.assess().unwrap(), ReviewReadiness::Blocked(_)));
        let (d,o) = a.sessions().unwrap();
        assert_eq!(d.database, Observed::Unavailable);
        assert_eq!(o.database, Observed::NotRun);
        let Observed::Recorded { evidence, .. } = d.local else { panic!("missing local release") };
        verify_reference(&a.directory, &f, a.manifest_digest, evidence, "dedicated", "local-release", "released").unwrap();
        assert!(verify_reference(&a.directory, &f, a.manifest_digest, evidence, "observer", "local-release", "released").is_err());
        let mut wrong = evidence; wrong.run = Digest([99;32]);
        assert!(verify_reference(&a.directory, &f, a.manifest_digest, wrong, "dedicated", "local-release", "released").is_err());
    }
    #[test]
    fn corruption_and_missing_manifest() {
        let t = Temp::new(); let f = fixture();
        let a = persist_pair(&t.0.join("a"), &f, &pair()).unwrap();
        let data = a.directory.join(DATA);
        let original = fs::read(&data).unwrap();
        fs::write(&data, b"corrupted").unwrap();
        assert!(a.verify().is_err());
        fs::write(&data, original).unwrap();
        a.verify().unwrap();
        fs::remove_file(a.directory.join(MANIFEST)).unwrap();
        assert!(a.verify().is_err());
    }
    #[test]
    fn no_overwrite_or_missing_parent() {
        let t = Temp::new(); let f = fixture(); let p = pair();
        let path = t.0.join("a");
        let a = persist_pair(&path, &f, &p).unwrap();
        assert!(persist_pair(&path, &f, &p).is_err());
        a.verify().unwrap();
        assert!(persist_pair(&t.0.join("missing").join("child"), &f, &p).is_err());
    }

    #[test]
    fn journal_cancelled_future_preserves_provisional_metadata() {
        use super::journal::{Journal, JournalState, Stage, recover};
        use std::{future::{Future, pending}, task::{Context, Poll, Wake, Waker}, sync::Arc};
        struct Noop;
        impl Wake for Noop { fn wake(self: Arc<Self>) {} }
        let t = Temp::new(); let mut f = fixture(); f.engine = Engine::SqlServer;
        let path = t.0.join("journal");
        let mut j = Journal::create(&path, &f).unwrap();
        let mut work = Box::pin(async {
            j.phase(Role::Dedicated, Stage::Acquire).unwrap();
            j.phase(Role::Dedicated, Stage::Acquired).unwrap();
            j.phase(Role::Dedicated, Stage::Observe).unwrap();
            let metadata = crate::capture::Metadata {
                database: "synthetic-db".into(), login: "synthetic-role".into(),
                version: "synthetic-version".into(), process_id: 42,
                lifetime: "synthetic-lifetime".into(), transport_lifetime: None, isolation: Isolation::ReadCommitted,
                encrypted: None, tls_version: None, tls_cipher: None, rcsi: Some(true),
            };
            j.basic(Role::Dedicated, &metadata).unwrap();
            j.phase(Role::Dedicated, Stage::Transport).unwrap();
            pending::<()>().await;
        });
        let waker = Waker::from(Arc::new(Noop));
        assert_eq!(work.as_mut().poll(&mut Context::from_waker(&waker)), Poll::Pending);
        drop(work); drop(j);
        let recovered = recover(&path, &f, None).unwrap();
        assert_eq!(recovered.state, JournalState::Interrupted);
        assert_eq!(recovered.records.len(), 6);
        assert_eq!(recovered.records[5], "phase\tdedicated\ttransport\n");
        let basic = &recovered.records[4];
        assert!(basic.starts_with("basic-provisional\tdedicated\n"));
        assert!(basic.contains(&format!("\tdatabase\t{}\n", hex(&sha256(b"synthetic-db").unwrap().0))));
        assert!(basic.contains("\teffective-encryption\tunavailable\n"));
        assert!(basic.contains("\tlocal-release\tunavailable\n"));
        assert!(basic.contains("\ttransport-close\tunavailable\n"));
        assert!(!basic.contains("synthetic-"));
    }

    #[test]
    fn journal_preserves_failure_and_unconfirmed_transport() {
        use super::journal::{Journal, JournalState, Stage, recover};
        let t = Temp::new(); let f = fixture(); let path = t.0.join("journal");
        let mut j = Journal::create(&path, &f).unwrap();
        j.require_new(Engine::PostgreSql).unwrap();
        assert!(j.require_new(Engine::SqlServer).is_err());
        j.phase(Role::Dedicated, Stage::Acquire).unwrap();
        j.phase(Role::Dedicated, Stage::Acquired).unwrap();
        j.phase(Role::Dedicated, Stage::Observe).unwrap();
        let mut first = Capture::acquired(Engine::PostgreSql, Role::Dedicated);
        first.failure = Some(Failure::MetadataUnavailable);
        j.snapshot(&first).unwrap();
        let second = Capture::not_acquired(Engine::PostgreSql, Role::Observer, Failure::PeerUnavailable);
        j.snapshot(&second).unwrap();
        j.phase(Role::Dedicated, Stage::Close).unwrap();
        first.finish(TransportDisposition::Unconfirmed);
        j.snapshot(&first).unwrap();
        let pair = j.finish(PairCapture::new(first, second)).unwrap();
        assert_eq!(pair.dedicated.failure, Some(Failure::MetadataUnavailable));
        assert!(j.phase(Role::Observer, Stage::Acquire).is_err());
        assert!(Journal::create(&path, &f).is_err());
        let recovered = recover(&path, &f, None).unwrap();
        assert_eq!(recovered.state, JournalState::Terminal);
        let terminal = recovered.records.last().unwrap();
        assert!(terminal.contains("\tdedicated\tfailure\tmetadata-unavailable\n"));
        assert!(terminal.contains("\tdedicated\ttransport-close\tunconfirmed\n"));
        assert!(terminal.contains("\tobserver\tdatabase\tnot-run\n"));
        let saved = persist_pair(&t.0.join("final"), &f, &pair).unwrap();
        assert!(matches!(saved.assess().unwrap(), ReviewReadiness::Blocked(_)));
        let mut wrong = f; wrong.run = Digest([99;32]);
        assert_eq!(recover(&path, &wrong, None).unwrap().state, JournalState::Corrupt);
        fs::remove_file(path.join("event-000009.v2")).unwrap();
        assert_eq!(recover(&path, &f, None).unwrap().state, JournalState::Interrupted);
        assert_eq!(recover(&path, &f, Some(recovered.tip)).unwrap().state, JournalState::Corrupt);
    }

    #[test]
    fn journal_corruption_preserves_verified_prefix() {
        use super::journal::{Journal, JournalState, Stage, recover};
        let t = Temp::new(); let f = fixture(); let path = t.0.join("journal");
        let mut j = Journal::create(&path, &f).unwrap();
        j.phase(Role::Dedicated, Stage::Acquire).unwrap();
        j.phase(Role::Dedicated, Stage::Acquired).unwrap();
        drop(j);
        let valid = recover(&path, &f, None).unwrap();
        assert_eq!(valid.records.len(), 3);
        let last = path.join("event-000003.v2");
        let original = fs::read(&last).unwrap();
        fs::write(&last, &original[..original.len()-1]).unwrap();
        let partial = recover(&path, &f, None).unwrap();
        assert_eq!(partial.state, JournalState::Corrupt);
        assert_eq!(partial.records, valid.records[..2]);
        fs::write(&last, &original).unwrap();
        assert_eq!(recover(&path, &f, Some(valid.tip)).unwrap().state, JournalState::Interrupted);
        fs::remove_file(path.join("event-000002.v2")).unwrap();
        let gap = recover(&path, &f, None).unwrap();
        assert_eq!(gap.state, JournalState::Corrupt);
        assert_eq!(gap.records.len(), 1);
    }

    #[test]
    fn journal_preappend_hash_failure_poisoned() {
        use super::journal::{Journal, Stage, recover};
        let t = Temp::new();
        let mut f = fixture();
        f.engine = Engine::SqlServer;
        let metadata = || crate::capture::Metadata {
            database: "x".repeat(MAX_FILE + 1), login: "synthetic-role".into(),
            version: "synthetic-version".into(), process_id: 42,
            lifetime: "synthetic-lifetime".into(), transport_lifetime: None, isolation: Isolation::ReadCommitted,
            encrypted: None, tls_version: None, tls_cipher: None, rcsi: Some(true),
        };
        for boundary in 0..3 {
            let path = t.0.join(format!("preappend-{boundary}"));
            let mut j = Journal::create(&path, &f).unwrap();
            let tip = recover(&path, &f, None).unwrap().tip;
            let mut first = Capture::acquired(f.engine, Role::Dedicated);
            first.metadata = Some(metadata());
            let second = Capture::not_acquired(f.engine, Role::Observer, Failure::PeerUnavailable);
            let error = match boundary {
                0 => j.snapshot(&first),
                1 => j.basic(Role::Dedicated, &metadata()),
                _ => j.finish(PairCapture::new(first, second)).map(|_| ()),
            };
            assert_eq!(error.unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert!(j.require_new(f.engine).is_err());
            assert!(j.phase(Role::Observer, Stage::Acquire).is_err());
            let recovered = recover(&path, &f, Some(tip)).unwrap();
            assert_eq!(recovered.records, vec!["start\n".to_string()]);
            assert_eq!(recovered.state, super::journal::JournalState::Interrupted);
        }
    }

    #[test]
    fn journal_write_fault_still_settles_both_owners() {
        use super::journal::{Journal, JournalState, PrimaryCause, Settlement, Stage, recover};
        use std::cell::Cell;
        let t = Temp::new(); let f = fixture(); let path = t.0.join("journal");
        let mut j = Journal::create(&path, &f).unwrap();
        j.phase(Role::Dedicated, Stage::Acquire).unwrap();
        let prior_tip = recover(&path, &f, None).unwrap().tip;
        // A real create_new collision, not a mocked success.
        let blocked = path.join("event-000003.v2");
        fs::write(&blocked, b"injected-collision").unwrap();
        let mut first = Capture::acquired(f.engine, Role::Dedicated);
        first.failure = Some(Failure::MetadataUnavailable);
        let mut second = Capture::acquired(f.engine, Role::Observer);
        let work = j.snapshot(&first);
        assert_eq!(work.as_ref().unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(j.phase(Role::Observer, Stage::Acquire).is_err());
        let calls = Cell::new(0);
        let mut settlement = Settlement::new(&first, &second, work);
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            settlement.close_owned(&mut j, Some(Role::Dedicated), &mut first, |role| { let calls = &calls; async move {
                assert_eq!(role, Role::Dedicated);
                calls.set(calls.get() + 1);
                TransportDisposition::Unconfirmed
            }}).await;
            settlement.close_owned(&mut j, Some(Role::Observer), &mut second, |role| { let calls = &calls; async move {
                assert_eq!(role, Role::Observer);
                calls.set(calls.get() + 1);
                TransportDisposition::Unconfirmed
            }}).await;
        });
        let Err(error) = settlement.finish(&mut j, first, second) else { panic!("incorrect success"); };
        assert_eq!(calls.get(), 2);
        assert_eq!(error.primary, PrimaryCause::Capture(Role::Dedicated, Failure::MetadataUnavailable));
        assert_eq!(error.persistence, io::ErrorKind::AlreadyExists);
        assert_eq!(error.dedicated.failure, Some(Failure::MetadataUnavailable));
        assert_eq!(error.dedicated.local, Some(LocalDisposition::Released));
        assert_eq!(error.observer.local, Some(LocalDisposition::Released));
        assert_eq!(error.dedicated.transport, Some(TransportDisposition::Unconfirmed));
        assert_eq!(error.observer.transport, Some(TransportDisposition::Unconfirmed));
        assert_eq!(error.observer.failure, Some(Failure::CloseUnconfirmed));
        assert_eq!(fs::read(&blocked).unwrap(), b"injected-collision");
        let recovered = recover(&path, &f, None).unwrap();
        assert_eq!(recovered.state, JournalState::Corrupt);
        assert_eq!(recovered.tip, prior_tip);
        assert_eq!(recovered.records.len(), 2);
    }

    #[test]
    fn journal_close_checkpoint_fault_retains_persistence_primary() {
        use super::journal::{Journal, PrimaryCause, Settlement, recover};
        use std::cell::Cell;
        let t = Temp::new(); let f = fixture(); let path = t.0.join("journal");
        let mut j = Journal::create(&path, &f).unwrap();
        // The first close phase succeeds (event 2); its snapshot fails at 3.
        fs::write(path.join("event-000003.v2"), b"collision").unwrap();
        let mut first = Capture::acquired(f.engine, Role::Dedicated);
        let mut second = Capture::acquired(f.engine, Role::Observer);
        let calls = Cell::new(0);
        let mut settlement = Settlement::new(&first, &second, Ok(()));
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(async {
            settlement.close_owned(&mut j, Some(()), &mut first, |_| async {
                calls.set(calls.get() + 1); TransportDisposition::ClosedObserved
            }).await;
            settlement.close_owned(&mut j, Some(()), &mut second, |_| async {
                calls.set(calls.get() + 1); TransportDisposition::Unconfirmed
            }).await;
        });
        let Err(error) = settlement.finish(&mut j, first, second) else { panic!("incorrect success"); };
        assert_eq!(calls.get(), 2);
        assert_eq!(error.primary, PrimaryCause::Persistence);
        assert_eq!(error.persistence, io::ErrorKind::AlreadyExists);
        assert_eq!(error.dedicated.transport, Some(TransportDisposition::ClosedObserved));
        assert_eq!(error.observer.transport, Some(TransportDisposition::Unconfirmed));
        assert_eq!(error.observer.failure, Some(Failure::CloseUnconfirmed));
        assert_eq!(recover(&path, &f, None).unwrap().records.len(), 2);
    }

    #[test]
    fn budget_preserves_close_reserve_and_absolute_cutoff() {
        use crate::capture::Budget;
        use std::time::Duration;
        let now = Instant::now();
        let budget = Budget::ending_at(now + Duration::from_secs(15));
        assert!(budget.connect().is_zero());
        assert!(budget.query().is_zero());
        assert!(budget.journal_deadline(20) <= Instant::now());
        assert!(budget.close_for(Role::Dedicated) <= Duration::from_secs(5));
        assert!(budget.close_for(Role::Observer) <= Duration::from_secs(10));
        let expired = Budget::ending_at(now - Duration::from_secs(1));
        assert!(expired.connect().is_zero());
        assert!(expired.query().is_zero());
        assert!(expired.close_for(Role::Dedicated).is_zero());
        assert!(expired.close_for(Role::Observer).is_zero());
        assert!(expired.journal_deadline(0) <= Instant::now());
    }

    #[test]
    fn timed_journal_refuses_expired_checkpoint_and_preserves_prefix() {
        use super::journal::{Journal, JournalState, BlockingDisposition, Stage, recover};
        use crate::capture::Budget;
        use std::time::Duration;
        let t = Temp::new(); let f = fixture(); let path = t.0.join("timed");
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let mut j = rt.block_on(Journal::create_timed(path.clone(), f)).unwrap();
        let before = recover(&path, &f, None).unwrap();
        assert!(j.budget().is_some());
        rt.block_on(j.phase_timed(Role::Dedicated, Stage::Acquire, 20)).unwrap();
        let after = recover(&path, &f, None).unwrap();
        assert_eq!(after.records.len(), 2);
        assert_ne!(after.tip, before.tip);
        assert_eq!(j.work_disposition(), BlockingDisposition::Joined);
        // No sleeping or racing a live timer: force an already spent budget.
        j.test_budget(Budget::ending_at(Instant::now() - Duration::from_secs(1)));
        let err = rt.block_on(j.phase_timed(Role::Observer, Stage::Acquire, 20)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert_eq!(j.work_disposition(), BlockingDisposition::NotStarted);
        assert!(j.phase(Role::Dedicated, Stage::Close).is_err());
        let recovered = recover(&path, &f, Some(after.tip)).unwrap();
        assert_eq!(recovered.state, JournalState::Interrupted);
        assert_eq!(recovered.records, after.records);
    }

    #[test]
    fn timed_out_started_blocking_worker_is_not_joined() {
        use super::journal::{BlockingDisposition, wait_worker};
        use std::sync::mpsc;
        use std::time::Duration;
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        rt.block_on(async {
            let handle = tokio::task::spawn_blocking(move || -> io::Result<()> {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                done_tx.send(()).unwrap();
                Ok(())
            });
            // A handshake proves the worker started and is blocked.
            started_rx.recv().unwrap();
            let deadline = Instant::now() - Duration::from_secs(1);
            let (result, disposition) = wait_worker(deadline, handle).await;
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
            assert_eq!(disposition, BlockingDisposition::Unconfirmed);
            assert!(matches!(done_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            release_tx.send(()).unwrap();
            done_rx.recv().unwrap();
        });
    }

    #[test]
    fn elapsed_worker_scope_stops_before_next_hash_or_file_write() {
        use std::time::Duration;
        let t = Temp::new(); let path = t.0.join("not-written");
        let expired_at = Instant::now() - Duration::from_secs(1);
        let error = with_worker_deadline(expired_at, || write_new(&path, b"synthetic")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(!path.exists());
        let error = with_worker_deadline(expired_at, || sha256(b"abc")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        // Scope restoration: ordinary offline verification remains usable.
        assert_eq!(hex(&sha256(b"abc").unwrap().0), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn settlement_exact_reserve_rejects_intermediate_snapshot_but_closes_observer() {
        use crate::capture::Budget;
        use super::journal::{BlockingDisposition, Journal, JournalState, PrimaryCause, Settlement, recover};
        use std::{cell::Cell, time::Duration};
        use std::sync::atomic::{AtomicU64, Ordering};
        static CLOCK_MS: AtomicU64 = AtomicU64::new(0);
        CLOCK_MS.store(0, Ordering::SeqCst);
        let t = Temp::new(); let f = fixture(); let path = t.0.join("settlement-boundary");
        let mut j = Journal::create(&path, &f).unwrap();
        let origin = Instant::now();
        let budget = Budget::with_test_clock(origin, Duration::from_secs(25), &CLOCK_MS);
        j.test_budget(budget);
        assert_eq!(budget.journal_deadline(20), origin + Duration::from_secs(5));
        let mut first = Capture::acquired(f.engine, Role::Dedicated);
        let mut second = Capture::acquired(f.engine, Role::Observer);
        let calls = Cell::new(0);
        let mut settlement = Settlement::new(&first, &second, Ok(()));
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let result = rt.block_on(async {
            settlement.close_owned(&mut j, Some(Role::Dedicated), &mut first, |r| {
                let calls = &calls;
                async move {
                    assert_eq!(r, Role::Dedicated);
                    calls.set(calls.get() + 1);
                    // Model elapsed checkpoint/dispatch time: real journal
                    // phase has already completed; no wall-clock sleep.
                    CLOCK_MS.store(5_000, Ordering::SeqCst);
                    assert_eq!(budget.close_for(r), Duration::from_secs(10));
                    assert_eq!(budget.close_deadline(r), origin + Duration::from_secs(15));
                    // Model the dedicated close consuming its whole allowance.
                    CLOCK_MS.store(15_000, Ordering::SeqCst);
                    assert_eq!(budget.journal_deadline(10), budget.now());
                    TransportDisposition::Unconfirmed
                }
            }).await;
            // The real intermediate snapshot has been refused by timed_event.
            assert_eq!(j.work_disposition(), BlockingDisposition::NotStarted);
            assert!(j.phase(Role::Observer, super::journal::Stage::Close).is_err());
            let prefix = recover(&path, &f, None).unwrap();
            assert_eq!(prefix.records, vec!["start\n".to_string(), "phase\tdedicated\tclose\n".to_string()]);
            assert_eq!(prefix.state, JournalState::Interrupted);
            settlement.close_owned(&mut j, Some(Role::Observer), &mut second, |r| {
                let calls = &calls;
                async move {
                    assert_eq!(r, Role::Observer);
                    calls.set(calls.get() + 1);
                    assert_eq!(budget.close_for(r), Duration::from_secs(10));
                    assert_eq!(budget.close_deadline(r), origin + Duration::from_secs(25));
                    CLOCK_MS.store(25_000, Ordering::SeqCst);
                    assert!(budget.close_for(r).is_zero());
                    TransportDisposition::Unconfirmed
                }
            }).await;
            settlement.finish_timed(&mut j, first, second).await
        });
        let Err(error) = result else { panic!("expired journal must not succeed"); };
        assert_eq!(calls.get(), 2);
        assert_eq!(error.primary, PrimaryCause::Capture(Role::Dedicated, Failure::CloseUnconfirmed));
        assert_eq!(error.persistence, io::ErrorKind::TimedOut);
        assert_eq!(error.persistence_work, BlockingDisposition::NotStarted);
        for outcome in [error.dedicated, error.observer] {
            assert_eq!(outcome.local, Some(LocalDisposition::Released));
            assert_eq!(outcome.transport, Some(TransportDisposition::Unconfirmed));
        }
        assert_eq!(recover(&path, &f, None).unwrap().records.len(), 2);
    }

    #[test]
    fn settlement_positive_margin_persists_both_closes_in_order() {
        use crate::capture::Budget;
        use super::journal::{Journal, JournalState, Settlement, recover};
        use std::time::Duration;
        use std::sync::atomic::{AtomicU64, Ordering};
        static CLOCK_MS: AtomicU64 = AtomicU64::new(0);
        CLOCK_MS.store(0, Ordering::SeqCst);
        let t = Temp::new(); let f = fixture(); let path = t.0.join("settlement-margin");
        let mut j = Journal::create(&path, &f).unwrap();
        let origin = Instant::now();
        let budget = Budget::with_test_clock(origin, Duration::from_secs(30), &CLOCK_MS);
        j.test_budget(budget);
        let mut first = Capture::acquired(f.engine, Role::Dedicated);
        let mut second = Capture::acquired(f.engine, Role::Observer);
        let mut settlement = Settlement::new(&first, &second, Ok(()));
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let pair = rt.block_on(async {
            settlement.close_owned(&mut j, Some(Role::Dedicated), &mut first, |r| async move {
                CLOCK_MS.store(4_000, Ordering::SeqCst);
                assert_eq!(budget.close_for(r), Duration::from_secs(10));
                CLOCK_MS.store(14_000, Ordering::SeqCst);
                assert_eq!(budget.journal_deadline(10), origin + Duration::from_secs(19));
                TransportDisposition::ClosedObserved
            }).await;
            let prefix = recover(&path, &f, None).unwrap();
            assert_eq!(prefix.records.len(), 3);
            assert!(prefix.records[2].contains("\tdedicated\ttransport-close\tclosed-observed\n"));
            // Model elapsed persistence/dispatch, leaving 11 s before the
            // observer phase: at most 1 s may be spent before its close.
            CLOCK_MS.store(19_000, Ordering::SeqCst);
            assert_eq!(budget.journal_deadline(10), origin + Duration::from_secs(20));
            settlement.close_owned(&mut j, Some(Role::Observer), &mut second, |r| async move {
                CLOCK_MS.store(20_000, Ordering::SeqCst);
                assert_eq!(budget.close_deadline(r), origin + Duration::from_secs(30));
                assert_eq!(budget.close_for(r), Duration::from_secs(10));
                CLOCK_MS.store(28_000, Ordering::SeqCst);
                TransportDisposition::Unconfirmed
            }).await;
            settlement.finish_timed(&mut j, first, second).await
        }).unwrap();
        assert_eq!(pair.dedicated.transport, Some(TransportDisposition::ClosedObserved));
        assert_eq!(pair.observer.transport, Some(TransportDisposition::Unconfirmed));
        let recovered = recover(&path, &f, None).unwrap();
        assert_eq!(recovered.state, JournalState::Terminal);
        assert_eq!(recovered.records.len(), 6);
        assert_eq!(recovered.records[1], "phase\tdedicated\tclose\n");
        assert_eq!(recovered.records[3], "phase\tobserver\tclose\n");
        assert!(recovered.records[4].contains("\tobserver\ttransport-close\tunconfirmed\n"));
        assert!(recovered.records[5].starts_with("terminal\n"));
    }

    #[test]
    fn settlement_exhausted_before_first_close_still_attempts_both() {
        use crate::capture::Budget;
        use super::journal::{BlockingDisposition, Journal, PrimaryCause, Settlement, recover};
        use std::{cell::Cell, time::Duration};
        use std::sync::atomic::{AtomicU64, Ordering};
        static CLOCK_MS: AtomicU64 = AtomicU64::new(25_000);
        CLOCK_MS.store(25_000, Ordering::SeqCst);
        let t = Temp::new(); let f = fixture(); let path = t.0.join("settlement-expired");
        let mut j = Journal::create(&path, &f).unwrap();
        let budget = Budget::with_test_clock(Instant::now(), Duration::from_secs(25), &CLOCK_MS);
        j.test_budget(budget);
        let mut first = Capture::acquired(f.engine, Role::Dedicated);
        let mut second = Capture::acquired(f.engine, Role::Observer);
        let calls = Cell::new(0);
        let mut settlement = Settlement::new(&first, &second, Ok(()));
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let result = rt.block_on(async {
            settlement.close_owned(&mut j, Some(Role::Dedicated), &mut first, |r| {
                let calls = &calls;
                async move {
                    assert!(budget.close_for(r).is_zero());
                    calls.set(calls.get() + 1);
                    TransportDisposition::Unconfirmed
                }
            }).await;
            settlement.close_owned(&mut j, Some(Role::Observer), &mut second, |r| {
                let calls = &calls;
                async move {
                    assert!(budget.close_for(r).is_zero());
                    calls.set(calls.get() + 1);
                    TransportDisposition::Unconfirmed
                }
            }).await;
            settlement.finish_timed(&mut j, first, second).await
        });
        let Err(error) = result else { panic!("expired budget must not succeed"); };
        assert_eq!(calls.get(), 2);
        assert_eq!(error.primary, PrimaryCause::Persistence);
        assert_eq!(error.persistence, io::ErrorKind::TimedOut);
        assert_eq!(error.persistence_work, BlockingDisposition::NotStarted);
        assert_eq!(error.dedicated.transport, Some(TransportDisposition::Unconfirmed));
        assert_eq!(error.observer.transport, Some(TransportDisposition::Unconfirmed));
        assert_eq!(recover(&path, &f, None).unwrap().records.len(), 1);
    }

    #[test]
    fn absolute_close_cutoff_never_restarts_an_expired_wait() {
        use crate::capture::bounded_until;
        use std::{cell::Cell, time::Duration};
        let cutoff = Instant::now() - Duration::from_secs(1);
        let polled = Cell::new(false);
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let result = rt.block_on(bounded_until(cutoff, Failure::CloseUnconfirmed, async {
            polled.set(true);
            TransportDisposition::ClosedObserved
        }));
        assert_eq!(result, Err(Failure::CloseUnconfirmed));
        assert!(!polled.get());
    }

    // The older structural-only fixtures use placeholder digests. Semantic
    // success tests must bind the declaration to the synthetic observations.
    fn semantic_fixture(engine: Engine) -> Fixture {
        let mut f = fixture();
        f.engine = engine;
        let d = semantic_metadata(engine, Role::Dedicated, 42);
        let o = semantic_metadata(engine, Role::Observer, 43);
        f.database = sha256(d.database.as_bytes()).unwrap();
        f.version = sha256(d.version.as_bytes()).unwrap();
        f.dedicated_role = sha256(d.login.as_bytes()).unwrap();
        f.observer_role = sha256(o.login.as_bytes()).unwrap();
        f
    }

    fn semantic_metadata(engine: Engine, role: Role, id: u64) -> crate::capture::Metadata {
        crate::capture::Metadata {
            database: match engine { Engine::PostgreSql => crate::postgres::DATABASE, Engine::SqlServer => crate::mssql::DATABASE }.into(),
            login: role.login().into(), version: "synthetic-version".into(), process_id: id,
            lifetime: format!("synthetic-life-{id}"), transport_lifetime: None, isolation: Isolation::ReadCommitted,
            encrypted: if engine == Engine::PostgreSql { Some(true) } else { None },
            tls_version: if engine == Engine::PostgreSql { Some("synthetic-protocol".into()) } else { None },
            tls_cipher: if engine == Engine::PostgreSql { Some("synthetic-cipher".into()) } else { None },
            rcsi: if engine == Engine::SqlServer { Some(true) } else { None },
        }
    }

    fn semantic_observe(j: &mut journal::Journal, engine: Engine, role: Role, id: u64) -> Capture {
        use journal::Stage;
        j.phase(role, Stage::Acquire).unwrap();
        j.phase(role, Stage::Acquired).unwrap();
        j.phase(role, Stage::Observe).unwrap();
        let mut m = semantic_metadata(engine, role, id);
        if engine == Engine::SqlServer {
            j.basic(role, &m).unwrap();
            j.phase(role, Stage::Transport).unwrap();
            m.transport_lifetime = Some("synthetic-transport".into());
            m.encrypted = Some(true);
        }
        let mut c = Capture::acquired(engine, role);
        let db = m.database.clone();
        c.record(m, &db);
        assert_eq!(c.failure, None);
        j.snapshot(&c).unwrap();
        c
    }

    fn semantic_close(j: &mut journal::Journal, c: &mut Capture) {
        j.phase(c.role, journal::Stage::Close).unwrap();
        c.finish(if c.engine == Engine::PostgreSql { TransportDisposition::ClosedObserved }
            else { TransportDisposition::Unconfirmed });
        j.snapshot(c).unwrap();
    }

    #[test]
    fn semantic_complete_both_engines_never_self_authorize() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, recover};
        let t = Temp::new();
        for (i, engine) in [Engine::PostgreSql, Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let path = t.0.join(format!("valid-{i}"));
            let mut j = Journal::create(&path, &f).unwrap();
            let mut a = semantic_observe(&mut j, engine, Role::Dedicated, 42);
            let mut b = semantic_observe(&mut j, engine, Role::Observer, 43);
            semantic_close(&mut j, &mut a); semantic_close(&mut j, &mut b);
            j.finish(PairCapture::new(a,b)).unwrap();
            let r = recover(&path, &f, None).unwrap();
            let report = recover(&path, &f, Some(r.tip)).unwrap().assess();
            assert_eq!(report.structural, JournalState::Terminal);
            assert_eq!(report.semantic, SemanticState::Complete);
            assert_eq!(report.first_invalid_event, None);
            assert_eq!(report.valid_events, r.records.len());
            assert!(report.expected_tip_matched);
            assert_eq!(report.review, if engine == Engine::PostgreSql {
                JournalReview::BlockedIndependentEvidence
            } else { JournalReview::BlockedCapture });
        }
    }

    #[test]
    fn semantic_rejects_hash_valid_out_of_order_and_duplicate_phases() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        for (i, phases) in [
            vec![(Role::Observer, Stage::Acquire)],
            vec![(Role::Dedicated, Stage::Acquire), (Role::Dedicated, Stage::Acquire)],
            vec![(Role::Dedicated, Stage::Acquire), (Role::Dedicated, Stage::Observe)],
        ].into_iter().enumerate() {
            let path = t.0.join(format!("bad-{i}"));
            let mut j = Journal::create(&path, &f).unwrap();
            for (role, phase) in phases { j.phase(role, phase).unwrap(); }
            let r = recover(&path, &f, None).unwrap();
            assert_eq!(r.state, JournalState::Interrupted);
            let report = r.assess();
            assert_eq!(report.semantic, SemanticState::Invalid);
            assert_eq!(report.first_invalid_event, Some(if i == 0 {2} else {3}));
            assert_eq!(report.valid_events, r.records.len()-1);
            assert_eq!(report.review, JournalReview::BlockedSemantics);
        }
    }

    #[test]
    fn semantic_f05_failure_and_skipped_observer_vs_invalid_acquisition() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        for bad in [false, true] {
            let path = t.0.join(if bad {"bad"} else {"good"});
            let mut j = Journal::create(&path, &f).unwrap();
            j.phase(Role::Dedicated, Stage::Acquire).unwrap();
            j.phase(Role::Dedicated, Stage::Acquired).unwrap();
            j.phase(Role::Dedicated, Stage::Observe).unwrap();
            let mut a = Capture::acquired(f.engine, Role::Dedicated);
            a.failure = Some(Failure::MetadataUnavailable);
            j.snapshot(&a).unwrap();
            if bad {
                j.phase(Role::Observer, Stage::Acquire).unwrap();
            } else {
                let b = Capture::not_acquired(f.engine, Role::Observer, Failure::PeerUnavailable);
                j.snapshot(&b).unwrap();
                semantic_close(&mut j, &mut a);
                j.finish(PairCapture::new(a,b)).unwrap();
            }
            let report = recover(&path, &f, None).unwrap().assess();
            if bad {
                assert_eq!(report.structural, JournalState::Interrupted);
                assert_eq!(report.semantic, SemanticState::Invalid);
                assert_eq!(report.first_invalid_event, Some(6));
                assert_eq!(report.review, JournalReview::BlockedSemantics);
            } else {
                assert_eq!(report.structural, JournalState::Terminal);
                assert_eq!(report.semantic, SemanticState::Complete);
                assert_eq!(report.review, JournalReview::BlockedCapture);
            }
        }
    }

    #[test]
    fn semantic_rejects_hash_valid_terminal_and_changed_close_metadata() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        for bad_close in [false,true] {
            let path = t.0.join(if bad_close {"close"} else {"terminal"});
            let mut j = Journal::create(&path,&f).unwrap();
            let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,42);
            let mut b = semantic_observe(&mut j,f.engine,Role::Observer,43);
            if bad_close { a.metadata.as_mut().unwrap().process_id = 77; }
            semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
            if !bad_close { a.metadata.as_mut().unwrap().process_id = 43; }
            j.finish(PairCapture::new(a,b)).unwrap();
            let r = recover(&path,&f,None).unwrap();
            assert_eq!(r.state, JournalState::Terminal);
            let report = recover(&path,&f,Some(r.tip)).unwrap().assess();
            assert!(report.expected_tip_matched);
            assert_eq!(report.semantic, SemanticState::Invalid);
            assert_eq!(report.review, JournalReview::BlockedSemantics);
            assert_eq!(report.first_invalid_event, Some(if bad_close {11} else {14}));
        }
    }

    #[test]
    fn semantic_sql_provisional_prefix_and_transport_contradiction() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        let path = t.0.join("provisional");
        let mut j = Journal::create(&path,&f).unwrap();
        j.phase(Role::Dedicated,Stage::Acquire).unwrap();
        j.phase(Role::Dedicated,Stage::Acquired).unwrap();
        j.phase(Role::Dedicated,Stage::Observe).unwrap();
        let mut m = semantic_metadata(f.engine,Role::Dedicated,42);
        j.basic(Role::Dedicated,&m).unwrap();
        j.phase(Role::Dedicated,Stage::Transport).unwrap();
        let valid = recover(&path,&f,None).unwrap();
        let report = valid.assess();
        assert_eq!(report.semantic,SemanticState::Incomplete);
        assert_eq!(report.valid_events,6);
        assert_eq!(report.review,JournalReview::BlockedInterrupted);
        m.process_id = 999;
        m.encrypted = Some(true);
        m.transport_lifetime = Some("synthetic-transport".into());
        let mut a = Capture::acquired(f.engine,Role::Dedicated);
        let db = m.database.clone(); a.record(m,&db);
        j.snapshot(&a).unwrap();
        let bad = recover(&path,&f,None).unwrap();
        assert_eq!(bad.state,JournalState::Interrupted);
        assert_eq!(bad.assess().first_invalid_event,Some(7));
        assert_eq!(bad.assess().review,JournalReview::BlockedSemantics);
        assert_eq!(&bad.records[..6],valid.records.as_slice());
        // Physical corruption remains a different classification.
        fs::write(path.join("event-000007.v2"),b"corrupt").unwrap();
        let corrupt = recover(&path,&f,None).unwrap();
        assert_eq!(corrupt.records,valid.records);
        let report = corrupt.assess();
        assert_eq!(report.structural,JournalState::Corrupt);
        assert_eq!(report.semantic,SemanticState::Incomplete);
        assert_eq!(report.valid_events,6);
        assert_eq!(report.review,JournalReview::BlockedStructure);
    }

    #[test]
    fn semantic_acquisition_failure_and_duplicate_identity_are_conservative() {
        use journal::{Journal, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let path = t.0.join("acquisition");
        let mut j = Journal::create(&path,&f).unwrap();
        j.phase(Role::Dedicated,Stage::Acquire).unwrap();
        let a = Capture::not_acquired(f.engine,Role::Dedicated,Failure::ConnectDeadline);
        let b = Capture::not_acquired(f.engine,Role::Observer,Failure::PeerUnavailable);
        j.snapshot(&a).unwrap(); j.snapshot(&b).unwrap();
        j.finish(PairCapture::new(a,b)).unwrap();
        let report = recover(&path,&f,None).unwrap().assess();
        assert_eq!(report.semantic,SemanticState::Complete);
        assert_eq!(report.review,JournalReview::BlockedCapture);

        let path = t.0.join("same-id");
        let mut j = Journal::create(&path,&f).unwrap();
        let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,42);
        let mut b = semantic_observe(&mut j,f.engine,Role::Observer,42);
        semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
        let pair = j.finish(PairCapture::new(a,b)).unwrap();
        assert_eq!(pair.distinct_ids,Some(false));
        assert_eq!(pair.dedicated.failure,Some(Failure::PreconditionFailed));
        let report = recover(&path,&f,None).unwrap().assess();
        assert_eq!(report.semantic,SemanticState::Complete);
        assert_eq!(report.review,JournalReview::BlockedCapture);
    }

    #[test]
    fn semantic_sql_stable_time_and_transport_are_independent() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        // Valid extension, substituted stable time, missing or empty connect_time,
        // and fabricated connect_time in the absence of an encryption observation.
        for mode in 0..5 {
            let path = t.0.join(format!("identity-{mode}"));
            let mut j = Journal::create(&path, &f).unwrap();
            let r = Role::Dedicated;
            j.phase(r, Stage::Acquire).unwrap();
            j.phase(r, Stage::Acquired).unwrap();
            j.phase(r, Stage::Observe).unwrap();
            let mut m = semantic_metadata(f.engine, r, 42);
            let stable = hex(&sha256(m.lifetime.as_bytes()).unwrap().0);
            let connect = hex(&sha256(b"synthetic-connect").unwrap().0);
            j.basic(r, &m).unwrap();
            j.phase(r, Stage::Transport).unwrap();
            let prefix = recover(&path, &f, None).unwrap();
            assert_eq!(prefix.assess().semantic, SemanticState::Incomplete);
            m.encrypted = if mode == 4 { None } else { Some(true) };
            m.transport_lifetime = match mode {
                2 => None, 3 => Some(String::new()), _ => Some("synthetic-connect".into()),
            };
            if mode == 1 { m.lifetime = "substituted-life".into(); }
            let mut a = Capture::acquired(f.engine, r);
            a.record(m, crate::mssql::DATABASE);
            j.snapshot(&a).unwrap();
            let actual = recover(&path, &f, None).unwrap();
            let actual = recover(&path, &f, Some(actual.tip)).unwrap();
            assert_eq!(actual.state, JournalState::Interrupted);
            assert_eq!(&actual.records[..6], prefix.records.as_slice());
            assert!(actual.assess().expected_tip_matched);
            assert!(actual.records[4].contains(&format!("\tsession-identity\t42:{stable}\n")));
            assert!(actual.records[4].contains("\ttransport-lifetime-digest\tunavailable\n"));
            if mode == 0 {
                assert!(actual.records[6].contains(&format!("\tsession-identity\t42:{stable}\n")));
                assert!(actual.records[6].contains(&format!("\ttransport-lifetime-digest\t{connect}\n")));
                assert!(!actual.records.join("").contains("synthetic-connect"));
                assert!(!actual.records.join("").contains("synthetic-life-42"));
                assert_eq!(actual.assess().semantic, SemanticState::Incomplete);
                assert_eq!(actual.assess().valid_events, 7);
            } else {
                assert_eq!(actual.assess().semantic, SemanticState::Invalid);
                assert_eq!(actual.assess().first_invalid_event, Some(7));
                assert_eq!(actual.assess().review, JournalReview::BlockedSemantics);
            }
        }
    }

    #[test]
    fn semantic_sql_transport_failure_retains_stable_provisional_identity() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        for (i, cause) in [Failure::QueryDeadline, Failure::MetadataUnavailable, Failure::InvalidMetadata].into_iter().enumerate() {
            let path = t.0.join(format!("transport-failure-{i}"));
            let mut j = Journal::create(&path, &f).unwrap();
            let r = Role::Dedicated;
            j.phase(r, Stage::Acquire).unwrap();
            j.phase(r, Stage::Acquired).unwrap();
            j.phase(r, Stage::Observe).unwrap();
            let m = semantic_metadata(f.engine, r, 42);
            let stable = hex(&sha256(m.lifetime.as_bytes()).unwrap().0);
            j.basic(r, &m).unwrap();
            j.phase(r, Stage::Transport).unwrap();
            let mut a = Capture::acquired(f.engine, r);
            a.record(m, crate::mssql::DATABASE);
            a.failure = Some(cause);
            j.snapshot(&a).unwrap();
            let b = Capture::not_acquired(f.engine, Role::Observer, Failure::PeerUnavailable);
            j.snapshot(&b).unwrap();
            semantic_close(&mut j, &mut a);
            assert_eq!(a.failure, Some(cause));
            j.finish(PairCapture::new(a,b)).unwrap();
            let actual = recover(&path,&f,None).unwrap();
            let report = actual.assess();
            assert_eq!(actual.state, JournalState::Terminal);
            assert_eq!(report.semantic, SemanticState::Complete);
            assert_eq!(report.review, JournalReview::BlockedCapture);
            for idx in [4,6,9] {
                assert!(actual.records[idx].contains(&format!("\tsession-identity\t42:{stable}\n")));
                assert!(actual.records[idx].contains("\ttransport-lifetime-digest\tunavailable\n"));
            }
            assert!(actual.records[6].contains(&format!("\tfailure\t{}\n",failure(cause))));
            assert!(actual.records[9].contains("\ttransport-close\tunconfirmed\n"));
            assert!(!actual.records.iter().any(|x| x == "phase\tobserver\tacquire\n"));
        }
    }

    #[test]
    fn semantic_observer_acquisition_failure_keeps_dedicated_identity() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, Stage, recover};
        let t = Temp::new();
        for (i, engine) in [Engine::PostgreSql, Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let path = t.0.join(format!("observer-failure-{i}"));
            let mut j = Journal::create(&path, &f).unwrap();
            let mut a = semantic_observe(&mut j, engine, Role::Dedicated, 42);
            j.phase(Role::Observer, Stage::Acquire).unwrap();
            let b = Capture::not_acquired(engine, Role::Observer, Failure::ConnectDeadline);
            j.snapshot(&b).unwrap();
            semantic_close(&mut j,&mut a);
            j.finish(PairCapture::new(a,b)).unwrap();
            let actual = recover(&path,&f,None).unwrap();
            assert_eq!(actual.state, JournalState::Terminal);
            assert_eq!(actual.assess().semantic, SemanticState::Complete);
            assert_eq!(actual.assess().review, JournalReview::BlockedCapture);
            assert!(actual.records.iter().any(|row| row.starts_with("snapshot\tobserver\n")
                && row.contains("\tfailure\tconnect-deadline\n")));
            assert!(!actual.records.iter().any(|x| x == "phase\tobserver\tacquired\n"));
        }
    }

    #[test]
    fn fixture_matching_complete_never_grants_authority() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, FixtureConsistency, recover};
        let t = Temp::new();
        for (i, engine) in [Engine::PostgreSql, Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let path = t.0.join(format!("matching-{i}"));
            let mut j = Journal::create(&path,&f).unwrap();
            let mut a = semantic_observe(&mut j,engine,Role::Dedicated,42);
            let prefix = recover(&path,&f,None).unwrap().assess();
            assert_eq!(prefix.fixture_consistency,FixtureConsistency::Partial);
            assert_eq!(prefix.fixture_observed_fields,3);
            assert!(prefix.fixture_mismatches.is_empty());
            assert_eq!(prefix.review,JournalReview::BlockedInterrupted);
            let mut b = semantic_observe(&mut j,engine,Role::Observer,43);
            semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
            j.finish(PairCapture::new(a,b)).unwrap();
            let recovered = recover(&path,&f,None).unwrap();
            let report = recover(&path,&f,Some(recovered.tip)).unwrap().assess();
            assert_eq!(report.structural,JournalState::Terminal);
            assert_eq!(report.semantic,SemanticState::Complete);
            assert_eq!(report.fixture_consistency,FixtureConsistency::Consistent);
            assert_eq!(report.fixture_observed_fields,6);
            assert!(report.fixture_mismatches.is_empty());
            assert!(report.expected_tip_matched);
            assert_eq!(report.capture_failed,engine == Engine::SqlServer);
            assert_eq!(report.review,if engine == Engine::PostgreSql {
                JournalReview::BlockedIndependentEvidence
            } else { JournalReview::BlockedCapture });
        }
    }

    #[test]
    fn fixture_each_declared_digest_mismatch_blocks_valid_terminal() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, FixtureConsistency, FixtureField, FixtureMismatch, recover};
        let t = Temp::new();
        let other = sha256(b"unrelated-synthetic-declaration").unwrap();
        for (i, engine) in [Engine::PostgreSql, Engine::SqlServer].into_iter().enumerate() {
            for index in 0..4 {
                let mut f = semantic_fixture(engine);
                let mut expected = Vec::new();
                let observer_event = if engine == Engine::PostgreSql { 9 } else { 11 };
                match index {
                    0 => {
                        f.database = other;
                        expected.push(FixtureMismatch { role:Role::Dedicated,field:FixtureField::Database,first_event:5 });
                        expected.push(FixtureMismatch { role:Role::Observer,field:FixtureField::Database,first_event:observer_event });
                    }
                    1 => {
                        f.version = other;
                        expected.push(FixtureMismatch { role:Role::Dedicated,field:FixtureField::Version,first_event:5 });
                        expected.push(FixtureMismatch { role:Role::Observer,field:FixtureField::Version,first_event:observer_event });
                    }
                    2 => {
                        f.dedicated_role = other;
                        expected.push(FixtureMismatch { role:Role::Dedicated,field:FixtureField::Role,first_event:5 });
                    }
                    _ => {
                        f.observer_role = other;
                        expected.push(FixtureMismatch { role:Role::Observer,field:FixtureField::Role,first_event:observer_event });
                    }
                }
                let path = t.0.join(format!("mismatch-{i}-{index}"));
                let mut j = Journal::create(&path,&f).unwrap();
                let mut a = semantic_observe(&mut j,engine,Role::Dedicated,42);
                let mut b = semantic_observe(&mut j,engine,Role::Observer,43);
                semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
                j.finish(PairCapture::new(a,b)).unwrap();
                let recovered = recover(&path,&f,None).unwrap();
                let report = recover(&path,&f,Some(recovered.tip)).unwrap().assess();
                assert_eq!(report.structural,JournalState::Terminal);
                assert_eq!(report.semantic,SemanticState::Complete);
                assert_eq!(report.first_invalid_event,None);
                assert_eq!(report.valid_events,recovered.records.len());
                assert!(report.expected_tip_matched);
                assert_eq!(report.fixture_consistency,FixtureConsistency::Discrepant);
                assert_eq!(report.fixture_observed_fields,6);
                assert_eq!(report.fixture_mismatches,expected);
                assert_eq!(report.capture_failed,engine == Engine::SqlServer);
                assert_eq!(report.review,JournalReview::BlockedFixtureMismatch);
                // Changing the declaration after recovery cannot turn the
                // existing chain into an internally matching chain.
                let different = semantic_fixture(engine);
                assert_eq!(recover(&path,&different,Some(recovered.tip)).unwrap().state,JournalState::Corrupt);
            }
        }
    }

    #[test]
    fn fixture_wrong_database_or_role_is_separately_a_capture_failure() {
        use journal::{Journal, JournalState, JournalReview, SemanticState, FixtureConsistency, FixtureField, FixtureMismatch, Stage, recover};
        let t = Temp::new();
        for (i, engine) in [Engine::PostgreSql, Engine::SqlServer].into_iter().enumerate() {
            for wrong_role in [false,true] {
                for declare_wrong_value in [false,true] {
                    let mut f = semantic_fixture(engine);
                    let mut m = semantic_metadata(engine,Role::Dedicated,42);
                    let (field,cause) = if wrong_role {
                        m.login = "synthetic-wrong-role".into();
                        if declare_wrong_value { f.dedicated_role = sha256(m.login.as_bytes()).unwrap(); }
                        (FixtureField::Role,Failure::WrongRole)
                    } else {
                        m.database = "synthetic-wrong-database".into();
                        if declare_wrong_value { f.database = sha256(m.database.as_bytes()).unwrap(); }
                        (FixtureField::Database,Failure::WrongDatabase)
                    };
                    let path = t.0.join(format!("wrong-{i}-{wrong_role}-{declare_wrong_value}"));
                    let mut j = Journal::create(&path,&f).unwrap();
                    let r = Role::Dedicated;
                    j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap();
                    j.phase(r,Stage::Observe).unwrap();
                    if engine == Engine::SqlServer { j.basic(r,&m).unwrap(); }
                    let mut a = Capture::acquired(engine,r);
                    let db = if engine == Engine::SqlServer { crate::mssql::DATABASE } else { crate::postgres::DATABASE };
                    a.record(m,db);
                    assert_eq!(a.failure,Some(cause));
                    j.snapshot(&a).unwrap();
                    let b = Capture::not_acquired(engine,Role::Observer,Failure::PeerUnavailable);
                    j.snapshot(&b).unwrap(); semantic_close(&mut j,&mut a);
                    assert_eq!(a.failure,Some(cause)); j.finish(PairCapture::new(a,b)).unwrap();
                    let recovered = recover(&path,&f,None).unwrap(); let report = recovered.assess();
                    assert_eq!(report.structural,JournalState::Terminal);
                    assert_eq!(report.semantic,SemanticState::Complete);
                    assert!(report.capture_failed);
                    assert_eq!(report.fixture_observed_fields,3);
                    assert!(!recovered.records.iter().any(|x| x == "phase\tobserver\tacquire\n"));
                    if declare_wrong_value {
                        assert_eq!(report.fixture_consistency,FixtureConsistency::Partial);
                        assert!(report.fixture_mismatches.is_empty());
                        assert_eq!(report.review,JournalReview::BlockedCapture);
                    } else {
                        assert_eq!(report.fixture_consistency,FixtureConsistency::Discrepant);
                        assert_eq!(report.fixture_mismatches,vec![FixtureMismatch { role:r,field,first_event:5 }]);
                        assert_eq!(report.review,JournalReview::BlockedFixtureMismatch);
                    }
                }
            }
        }
    }

    #[test]
    fn fixture_missing_and_provisional_observations_remain_conservative() {
        use journal::{Journal, JournalReview, JournalState, SemanticState, FixtureConsistency, FixtureField, FixtureMismatch, Stage, recover};
        let t = Temp::new(); let mut f = semantic_fixture(Engine::SqlServer);
        let path = t.0.join("no-metadata");
        let mut j = Journal::create(&path,&f).unwrap();
        let start = recover(&path,&f,None).unwrap().assess();
        assert_eq!(start.fixture_consistency,FixtureConsistency::Unobserved);
        assert_eq!(start.fixture_observed_fields,0);
        j.phase(Role::Dedicated,Stage::Acquire).unwrap();
        let a = Capture::not_acquired(f.engine,Role::Dedicated,Failure::ConnectDeadline);
        let b = Capture::not_acquired(f.engine,Role::Observer,Failure::PeerUnavailable);
        j.snapshot(&a).unwrap(); j.snapshot(&b).unwrap(); j.finish(PairCapture::new(a,b)).unwrap();
        let no = recover(&path,&f,None).unwrap().assess();
        assert_eq!(no.semantic,SemanticState::Complete);
        assert_eq!(no.fixture_consistency,FixtureConsistency::Unobserved);
        assert_eq!(no.fixture_observed_fields,0); assert!(no.fixture_mismatches.is_empty());
        assert!(no.capture_failed); assert_eq!(no.review,JournalReview::BlockedCapture);

        f.version = sha256(b"synthetic-wrong-version").unwrap();
        let path = t.0.join("provisional-mismatch");
        let mut j = Journal::create(&path,&f).unwrap();
        let r = Role::Dedicated;
        j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap(); j.phase(r,Stage::Observe).unwrap();
        j.basic(r,&semantic_metadata(f.engine,r,42)).unwrap();
        let prefix = recover(&path,&f,None).unwrap();
        let report = prefix.assess();
        assert_eq!(report.structural,JournalState::Interrupted);
        assert_eq!(report.semantic,SemanticState::Incomplete);
        assert_eq!(report.fixture_consistency,FixtureConsistency::Discrepant);
        assert_eq!(report.fixture_observed_fields,3);
        assert_eq!(report.fixture_mismatches,vec![FixtureMismatch { role:r,field:FixtureField::Version,first_event:5 }]);
        assert_eq!(report.review,JournalReview::BlockedFixtureMismatch);
        assert!(!report.capture_failed);
        // A later invalid transition cannot remove the prior mismatch or
        // transform the recovered prefix into independent evidence.
        j.phase(Role::Observer,Stage::Acquire).unwrap();
        let invalid = recover(&path,&f,None).unwrap();
        let report = invalid.assess();
        assert_eq!(report.structural,JournalState::Interrupted);
        assert_eq!(report.semantic,SemanticState::Invalid);
        assert_eq!(report.first_invalid_event,Some(6));
        assert_eq!(report.valid_events,5);
        assert_eq!(&invalid.records[..5],prefix.records.as_slice());
        assert_eq!(report.fixture_consistency,FixtureConsistency::Discrepant);
        assert_eq!(report.fixture_mismatches.len(),1);
        assert_eq!(report.review,JournalReview::BlockedSemantics);
    }

    #[test]
    fn fixture_observed_version_change_on_one_session_is_attributed_to_that_role() {
        use journal::{Journal, JournalReview, SemanticState, FixtureConsistency, FixtureMismatch, FixtureField, Stage, recover};
        let t = Temp::new();
        for (i,engine) in [Engine::PostgreSql,Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let path = t.0.join(format!("observer-version-{i}"));
            let mut j = Journal::create(&path,&f).unwrap();
            let mut a = semantic_observe(&mut j,engine,Role::Dedicated,42);
            let r = Role::Observer;
            j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap(); j.phase(r,Stage::Observe).unwrap();
            let mut m = semantic_metadata(engine,r,43);
            m.version = "synthetic-different-observed-version".into();
            if engine == Engine::SqlServer {
                j.basic(r,&m).unwrap(); j.phase(r,Stage::Transport).unwrap();
                m.encrypted = Some(true); m.transport_lifetime = Some("synthetic-transport".into());
            }
            let mut b = Capture::acquired(engine,r); let db = m.database.clone(); b.record(m,&db);
            assert_eq!(b.failure,None); j.snapshot(&b).unwrap();
            semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b); j.finish(PairCapture::new(a,b)).unwrap();
            let report = recover(&path,&f,None).unwrap().assess();
            assert_eq!(report.semantic,SemanticState::Complete);
            assert_eq!(report.fixture_consistency,FixtureConsistency::Discrepant);
            assert_eq!(report.fixture_observed_fields,6);
            assert_eq!(report.fixture_mismatches,vec![FixtureMismatch { role:r,field:FixtureField::Version,
                first_event:if engine == Engine::PostgreSql {9} else {11} }]);
            assert_eq!(report.review,JournalReview::BlockedFixtureMismatch);
        }
    }

    fn assert_archive_value<T: Copy + PartialEq + std::fmt::Debug>(
        item: Observed<T>, value: T, f: &Fixture, digest: Digest, sequence: u64,
    ) {
        assert_eq!(item, Observed::Recorded { value, evidence: EvidenceRef {
            run: f.run, engine: f.engine, file: digest, sequence,
        } });
    }

    #[test]
    fn reconstructed_partial_archive_survives_writer_and_pair_drop() {
        let t = Temp::new(); let f = fixture(); let path = t.0.join("detached-partial");
        let (data, manifest) = {
            let p = pair();
            let writer = persist_pair(&path,&f,&p).unwrap();
            writer.digests()
        };
        let restored = reconstruct_archive(&path,&f,manifest).unwrap();
        assert_eq!(restored.fixture,f);
        assert_eq!(restored.data_digest,data); assert_eq!(restored.manifest_digest,manifest);
        assert_archive_value(restored.dedicated.failure,Some(Failure::MetadataUnavailable),&f,data,1);
        assert_archive_value(restored.observer.failure,Some(Failure::PeerUnavailable),&f,data,20);
        assert_archive_value(restored.dedicated.session.local,LocalDisposition::Released,&f,data,15);
        assert_archive_value(restored.dedicated.session.transport,TransportDisposition::Unconfirmed,&f,data,16);
        let d = restored.dedicated.session; let o = restored.observer.session;
        assert_eq!(d.database,Observed::Unavailable); assert_eq!(o.database,Observed::NotRun);
        assert_eq!(d.identity,Observed::Unavailable); assert_eq!(o.identity,Observed::NotRun);
        assert_eq!(d.transport_encrypted,Observed::Unavailable); assert_eq!(o.transport_encrypted,Observed::NotRun);
        assert_eq!(d.rcsi,Observed::NotRun); assert_eq!(o.rcsi,Observed::NotRun);
        assert_eq!(d.tls_protocol_digest,Observed::Unavailable); assert_eq!(o.tls_protocol_digest,Observed::NotRun);
        assert_eq!(d.tls_cipher_digest,Observed::Unavailable); assert_eq!(o.tls_cipher_digest,Observed::NotRun);
        assert_eq!(d.transport_lifetime_digest,Observed::NotRun); assert_eq!(o.transport_lifetime_digest,Observed::NotRun);
        assert_eq!(d.ordinary_permissions,Observed::Unavailable); assert_eq!(o.ordinary_permissions,Observed::Unavailable);
        assert_eq!(restored.distinct_ids,Observed::Unavailable);
    }

    #[test]
    fn reconstructed_complete_archive_retains_typed_fields_and_references_both_engines() {
        let t = Temp::new();
        for (i,engine) in [Engine::PostgreSql,Engine::SqlServer].into_iter().enumerate() {
            let path = t.0.join(format!("detached-complete-{i}"));
            let f = semantic_fixture(engine);
            let (data,manifest) = {
                let mut captures = Vec::new();
                for (r,pid) in [(Role::Dedicated,42),(Role::Observer,43)] {
                    let mut m = semantic_metadata(engine,r,pid);
                    if engine == Engine::SqlServer {
                        m.encrypted = Some(true); m.transport_lifetime = Some(format!("synthetic-connect-{pid}"));
                    }
                    let db = m.database.clone(); let mut c = Capture::acquired(engine,r);
                    c.record(m,&db); c.finish(if engine == Engine::PostgreSql {
                        TransportDisposition::ClosedObserved
                    } else { TransportDisposition::Unconfirmed });
                    captures.push(c);
                }
                let b = captures.pop().unwrap(); let a = captures.pop().unwrap();
                let p = PairCapture::new(a,b);
                let writer = persist_pair(&path,&f,&p).unwrap();
                assert!(matches!(writer.assess().unwrap(),ReviewReadiness::Blocked(_)));
                writer.digests()
            };
            let restored = reconstruct_archive(&path,&f,manifest).unwrap();
            assert_archive_value(restored.distinct_ids,true,&f,data,39);
            for (r,role_digest,pid,base) in [
                (restored.dedicated,f.dedicated_role,42,0),
                (restored.observer,f.observer_role,43,19),
            ] {
                let s = r.session;
                let failure = if engine == Engine::SqlServer { Some(Failure::CloseUnconfirmed) } else { None };
                assert_archive_value(r.failure,failure,&f,data,base+1);
                assert_archive_value(s.role,role_digest,&f,data,base+2);
                assert_archive_value(s.server_version,f.version,&f,data,base+5);
                assert_archive_value(s.transport_encrypted,true,&f,data,base+10);
                assert_archive_value(s.database,f.database,&f,data,base+11);
                assert_archive_value(s.identity,SessionIdentity { process_id:pid,
                    lifetime:sha256(format!("synthetic-life-{pid}").as_bytes()).unwrap() },&f,data,base+12);
                assert_archive_value(s.isolation,Isolation::ReadCommitted,&f,data,base+13);
                assert_archive_value(s.local,LocalDisposition::Released,&f,data,base+15);
                if engine == Engine::SqlServer {
                    assert_archive_value(s.rcsi,true,&f,data,base+14);
                    assert_archive_value(s.transport,TransportDisposition::Unconfirmed,&f,data,base+16);
                    assert_archive_value(s.transport_lifetime_digest,sha256(format!("synthetic-connect-{pid}").as_bytes()).unwrap(),&f,data,base+19);
                    assert_eq!(s.tls_protocol_digest,Observed::Unavailable);
                    assert_eq!(s.tls_cipher_digest,Observed::Unavailable);
                } else {
                    assert_archive_value(s.transport,TransportDisposition::ClosedObserved,&f,data,base+16);
                    assert_archive_value(s.tls_protocol_digest,sha256(b"synthetic-protocol").unwrap(),&f,data,base+17);
                    assert_archive_value(s.tls_cipher_digest,sha256(b"synthetic-cipher").unwrap(),&f,data,base+18);
                    assert_eq!(s.rcsi,Observed::NotRun); assert_eq!(s.transport_lifetime_digest,Observed::NotRun);
                }
                assert_eq!(s.ordinary_permissions,Observed::Unavailable);
                assert_eq!(s.fixture_binding,Observed::Unavailable);
                assert_eq!(s.tls_destination,Observed::Unavailable);
                assert_eq!(s.certificate_profile,Observed::Unavailable);
                assert_eq!(s.tls_chain_validated,Observed::Unavailable);
                assert_eq!(s.tls_name_validated,Observed::Unavailable);
            }
        }
    }

    #[test]
    fn reconstructed_archive_rejects_altered_content_manifest_and_declared_fixture() {
        let t = Temp::new(); let f = fixture(); let path = t.0.join("detached-corruption");
        let (_,expected) = persist_pair(&path,&f,&pair()).unwrap().digests();
        let data_file = path.join(DATA); let manifest_file = path.join(MANIFEST);
        let original_data = fs::read(&data_file).unwrap(); let original_manifest = fs::read(&manifest_file).unwrap();
        assert!(reconstruct_archive(&path,&f,expected).is_ok());
        let mut wrong = f; wrong.run = Digest([99;32]);
        assert!(reconstruct_archive(&path,&wrong,expected).is_err());
        wrong = f; wrong.engine = Engine::SqlServer;
        assert!(reconstruct_archive(&path,&wrong,expected).is_err());
        assert!(reconstruct_archive(&path,&f,Digest([0;32])).is_err());
        let changed = String::from_utf8(original_data.clone()).unwrap()
            .replace("\tfailure\tmetadata-unavailable\n","\tfailure\tinvalid-metadata\n");
        assert_ne!(changed.as_bytes(),original_data.as_slice());
        let changed_digest = sha256(changed.as_bytes()).unwrap();
        let new_manifest = manifest_bytes(&f,changed_digest,changed.len());
        fs::write(&data_file,&changed).unwrap(); fs::write(&manifest_file,&new_manifest).unwrap();
        // A self-consistent replacement still fails against the separately retained digest.
        assert!(reconstruct_archive(&path,&f,expected).is_err());
        fs::write(&data_file,&original_data).unwrap(); fs::write(&manifest_file,&original_manifest).unwrap();
        assert!(reconstruct_archive(&path,&f,expected).is_ok());
        fs::remove_file(&manifest_file).unwrap();
        assert!(reconstruct_archive(&path,&f,expected).is_err());
        fs::write(&manifest_file,&original_manifest).unwrap(); fs::remove_file(&data_file).unwrap();
        assert!(reconstruct_archive(&path,&f,expected).is_err());
    }

    #[test]
    fn reconstructed_archive_rejects_noncanonical_records_even_with_matching_digests() {
        let t = Temp::new(); let f = fixture(); let path = t.0.join("detached-grammar");
        let (_,expected) = persist_pair(&path,&f,&pair()).unwrap().digests();
        let original = fs::read_to_string(path.join(DATA)).unwrap();
        assert!(reconstruct_archive(&path,&f,expected).is_ok());
        for malformed in [
            original.replace("1\tdedicated\tfailure","01\tdedicated\tfailure"),
            original.replace("1\tdedicated\tfailure","1\tobserver\tfailure"),
            original.replace("\tordinary-role\t","\tversion\t"),
            original.replace("\tordinary-permissions\tunavailable","\tordinary-permissions\ttrue"),
            original.replace("\tlocal-release\treleased","\tlocal-release\tunknown"),
            original.replace("h03-capture-v2","h03-capture-v1"),
        ] {
            assert_ne!(malformed,original);
            let digest = sha256(malformed.as_bytes()).unwrap();
            let manifest = manifest_bytes(&f,digest,malformed.len());
            let supplied = sha256(manifest.as_bytes()).unwrap();
            fs::write(path.join(DATA),malformed).unwrap(); fs::write(path.join(MANIFEST),manifest).unwrap();
            assert!(verify_archive(&path,&f,supplied).is_err());
            assert!(reconstruct_archive(&path,&f,supplied).is_err());
        }
    }

    fn linked_archives(jdir: &Path, adir: &Path, f: &Fixture, pid: u64) -> (Digest,Digest) {
        let mut j = journal::Journal::create(jdir,f).unwrap();
        let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,pid);
        let mut b = semantic_observe(&mut j,f.engine,Role::Observer,pid+1);
        semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
        let pair = PairCapture::new(a,b);
        j.finish(pair.clone()).unwrap();
        let (_,manifest) = persist_pair(adir,f,&pair).unwrap().digests();
        (journal::recover(jdir,f,None).unwrap().tip,manifest)
    }

    #[test]
    fn typed_journal_terminal_references_and_archive_correlation() {
        use journal::{EventKind,CorrelationState,SemanticState,JournalReview};
        let t = Temp::new();
        for (i,engine) in [Engine::PostgreSql,Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let jd = t.0.join(format!("typed-j-{i}")); let ad = t.0.join(format!("typed-a-{i}"));
            let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
            let typed = journal::recover_typed(&jd,&f,Some(tip)).unwrap();
            assert_eq!(typed.fixture,f); assert_eq!(typed.tip,tip);
            assert_eq!(typed.report.semantic,SemanticState::Complete);
            assert_eq!(typed.events.len(),typed.structural_events);
            let last = typed.events.last().unwrap();
            assert_eq!(last.source.chain_digest,tip);
            let EventKind::Terminal { dedicated,observer,distinct_ids } = last.kind else { panic!("missing terminal") };
            let file = last.source.file_digest;
            assert_ne!(file,tip);
            assert_eq!(file,sha256(&fs::read(jd.join(format!("event-{:06}.v2",last.source.event_sequence))).unwrap()).unwrap());
            assert_archive_value(distinct_ids,true,&f,file,39);
            assert_archive_value(dedicated.session.identity,SessionIdentity {
                process_id:42,lifetime:sha256(b"synthetic-life-42").unwrap()
            },&f,file,12);
            assert_archive_value(observer.session.database,f.database,&f,file,30);
            let Observed::Recorded { evidence, .. } = distinct_ids else { panic!("missing pair observation") };
            journal::verify_journal_reference(&jd,&f,tip,last.source,evidence,"pair","distinct-ids","true").unwrap();
            let mut wrong = last.source; wrong.event_sequence -= 1;
            assert!(journal::verify_journal_reference(&jd,&f,tip,wrong,evidence,"pair","distinct-ids","true").is_err());
            let mut wrong = evidence; wrong.file = tip;
            assert!(journal::verify_journal_reference(&jd,&f,tip,last.source,wrong,"pair","distinct-ids","true").is_err());
            assert!(journal::verify_journal_reference(&jd,&f,tip,last.source,evidence,"pair","distinct-ids","false").is_err());
            let archive = reconstruct_archive(&ad,&f,manifest).unwrap();
            let Observed::Recorded { evidence, .. } = archive.distinct_ids else { panic!("missing pair observation") };
            verify_reference(&ad,&f,manifest,evidence,"pair","distinct-ids","true").unwrap();
            let report = journal::correlate_final_archive(&jd,&ad,&f,tip,manifest).unwrap();
            assert_eq!(report.state,CorrelationState::Matched);
            assert_eq!(report.archive_digest,archive.data_digest);
            assert_eq!(report.manifest_digest,manifest); assert_eq!(report.journal_tip,tip);
            assert_eq!(report.journal.review,if engine == Engine::PostgreSql {
                JournalReview::BlockedIndependentEvidence
            } else { JournalReview::BlockedCapture });
            let (field,value,observed) = if engine == Engine::PostgreSql {
                ("tls-protocol-digest",sha256(b"synthetic-protocol").unwrap(),dedicated.session.tls_protocol_digest)
            } else {
                ("transport-lifetime-digest",sha256(b"synthetic-transport").unwrap(),dedicated.session.transport_lifetime_digest)
            };
            let Observed::Recorded { value: actual,evidence } = observed else { panic!("missing digest") };
            assert_eq!(actual,value);
            journal::verify_journal_reference(&jd,&f,tip,last.source,evidence,"dedicated",field,&hex(&value.0)).unwrap();
            assert!(journal::verify_journal_reference(&jd,&f,tip,last.source,evidence,"observer",field,&hex(&value.0)).is_err());
        }
    }

    #[test]
    fn typed_journal_partial_metadata_and_invalid_suffix_preserve_accepted_prefix() {
        use journal::{EventKind,Journal,Stage,SemanticState,JournalState};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer); let path = t.0.join("typed-partial");
        let mut j = Journal::create(&path,&f).unwrap(); let r = Role::Dedicated;
        j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap();
        j.phase(r,Stage::Observe).unwrap();
        j.basic(r,&semantic_metadata(f.engine,r,42)).unwrap();
        j.phase(r,Stage::Transport).unwrap();
        let prefix_tip = journal::recover(&path,&f,None).unwrap().tip;
        let typed = journal::recover_typed(&path,&f,Some(prefix_tip)).unwrap();
        assert_eq!(typed.report.semantic,SemanticState::Incomplete); assert_eq!(typed.events.len(),6);
        let event = typed.events[4];
        let EventKind::Snapshot { role,provisional,observation } = event.kind else { panic!("missing snapshot") };
        assert_eq!(role,r); assert!(provisional);
        assert_archive_value(observation.session.identity,SessionIdentity {
            process_id:42,lifetime:sha256(b"synthetic-life-42").unwrap()
        },&f,event.source.file_digest,12);
        assert_eq!(observation.session.transport_encrypted,Observed::Unavailable);
        assert_eq!(observation.session.transport_lifetime_digest,Observed::Unavailable);
        assert_eq!(observation.session.local,Observed::Unavailable);
        let Observed::Recorded { evidence, .. } = observation.session.database else { panic!("missing database") };
        journal::verify_journal_reference(&path,&f,prefix_tip,event.source,evidence,"dedicated","database",&hex(&f.database.0)).unwrap();
        j.phase(Role::Observer,Stage::Acquire).unwrap();
        let invalid_tip = journal::recover(&path,&f,None).unwrap().tip;
        let invalid = journal::recover_typed(&path,&f,Some(invalid_tip)).unwrap();
        assert_eq!(invalid.report.semantic,SemanticState::Invalid); assert_eq!(invalid.report.first_invalid_event,Some(7));
        assert_eq!(invalid.structural_events,7); assert_eq!(invalid.events,typed.events);
        assert!(journal::verify_journal_reference(&path,&f,invalid_tip,event.source,evidence,"dedicated","database",&hex(&f.database.0)).is_err());
        let mut paths: Vec<_> = fs::read_dir(&path).unwrap().map(|e|e.unwrap().path()).collect();
        paths.sort(); fs::write(paths.last().unwrap(),b"corrupt").unwrap();
        let corrupted = journal::recover_typed(&path,&f,Some(prefix_tip)).unwrap();
        assert_eq!(corrupted.report.structural,JournalState::Corrupt);
        assert_eq!(corrupted.events,typed.events); assert!(!corrupted.report.expected_tip_matched);
    }

    #[test]
    fn typed_journal_blocks_nonmatching_archive_and_wrong_expected_digests() {
        use journal::CorrelationState;
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("journal-one"); let ad = t.0.join("archive-one");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let other_j = t.0.join("journal-two"); let other_a = t.0.join("archive-two");
        let (_,other_manifest) = linked_archives(&other_j,&other_a,&f,99);
        let report = journal::correlate_final_archive(&jd,&other_a,&f,tip,other_manifest).unwrap();
        assert_eq!(report.state,CorrelationState::Mismatch { first_sequence:12 });
        assert_eq!(journal::correlate_final_archive(&jd,&ad,&f,Digest([0;32]),manifest).unwrap().state,
            CorrelationState::BlockedJournal);
        assert!(journal::correlate_final_archive(&jd,&ad,&f,tip,other_manifest).is_err());
        let incomplete = t.0.join("incomplete"); journal::Journal::create(&incomplete,&f).unwrap();
        let incomplete_tip = journal::recover(&incomplete,&f,None).unwrap().tip;
        assert_eq!(journal::correlate_final_archive(&incomplete,&ad,&f,incomplete_tip,manifest).unwrap().state,
            CorrelationState::BlockedJournal);
    }

    #[test]
    fn typed_journal_transport_failure_correlates_without_inventing_observations() {
        use journal::{EventKind,Stage,Journal,CorrelationState,JournalReview};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        let jd = t.0.join("failed-j"); let ad = t.0.join("failed-a");
        let mut j = Journal::create(&jd,&f).unwrap(); let r = Role::Dedicated;
        j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap(); j.phase(r,Stage::Observe).unwrap();
        let m = semantic_metadata(f.engine,r,42);
        j.basic(r,&m).unwrap(); j.phase(r,Stage::Transport).unwrap();
        let mut a = Capture::acquired(f.engine,r); a.record(m,crate::mssql::DATABASE);
        a.failure = Some(Failure::QueryDeadline); j.snapshot(&a).unwrap();
        let b = Capture::not_acquired(f.engine,Role::Observer,Failure::PeerUnavailable);
        j.snapshot(&b).unwrap(); semantic_close(&mut j,&mut a);
        let pair = PairCapture::new(a,b); j.finish(pair.clone()).unwrap();
        let (_,manifest) = persist_pair(&ad,&f,&pair).unwrap().digests();
        let tip = journal::recover(&jd,&f,None).unwrap().tip;
        let typed = journal::recover_typed(&jd,&f,Some(tip)).unwrap();
        let last = typed.events.last().unwrap();
        let EventKind::Terminal { dedicated,observer,distinct_ids } = last.kind else { panic!("missing terminal") };
        assert_archive_value(dedicated.failure,Some(Failure::QueryDeadline),&f,last.source.file_digest,1);
        assert_archive_value(dedicated.session.transport,TransportDisposition::Unconfirmed,&f,last.source.file_digest,16);
        assert_eq!(dedicated.session.transport_lifetime_digest,Observed::Unavailable);
        assert_eq!(observer.session.identity,Observed::NotRun);
        assert_eq!(distinct_ids,Observed::Unavailable);
        let Observed::Recorded { evidence, .. } = dedicated.failure else { panic!("missing failure") };
        journal::verify_journal_reference(&jd,&f,tip,last.source,evidence,"dedicated","failure","query-deadline").unwrap();
        let fake = EvidenceRef { run:f.run,engine:f.engine,file:last.source.file_digest,sequence:19 };
        assert!(journal::verify_journal_reference(&jd,&f,tip,last.source,fake,"dedicated","transport-lifetime-digest","unavailable").is_err());
        let report = journal::correlate_final_archive(&jd,&ad,&f,tip,manifest).unwrap();
        assert_eq!(report.state,CorrelationState::Matched);
        assert_eq!(report.journal.review,JournalReview::BlockedCapture);
    }

    // The fixture, custodian identity, record locator and pinned digest are
    // synthetic independent inputs; these tests never establish real custody.
    fn synthetic_custody(f: Fixture, tip: Digest, manifest: Digest, data: Digest)
        -> (custody::CustodyDeclaration,String,custody::CustodyExpectation) {
        let d = custody::CustodyDeclaration { custodian:Digest([81;32]),record:Digest([82;32]),
            journal_tip:tip,archive_manifest:manifest,archive_data:data };
        let bytes = custody::declaration_bytes(&f,d).unwrap();
        let expected = custody::CustodyExpectation { fixture:f,custodian:d.custodian,record:d.record,
            receipt_digest:sha256(bytes.as_bytes()).unwrap() };
        (d,bytes,expected)
    }

    #[test]
    fn custody_pinned_declaration_correlates_both_engines_without_authority() {
        use custody::{CustodyConsistency,IndependentAuthority};
        use journal::JournalReview;
        let t = Temp::new();
        for (i,engine) in [Engine::PostgreSql,Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine); let jd = t.0.join(format!("custody-j-{i}"));
            let ad = t.0.join(format!("custody-a-{i}"));
            let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
            let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
            let (d,bytes,expected) = synthetic_custody(f,tip,manifest,data);
            assert_eq!(custody::verify_declaration(bytes.as_bytes(),&expected).unwrap(),d);
            let report = custody::verify_final_custody(bytes.as_bytes(),&expected,&jd,&ad).unwrap();
            assert_eq!(report.receipt_digest,expected.receipt_digest);
            assert_eq!(report.declaration,d);
            assert_eq!(report.consistency,CustodyConsistency::ConsistentDeclaration);
            assert_eq!(report.independent_authority,IndependentAuthority::NotEstablished);
            assert_eq!(report.correlation.journal_tip,tip);
            assert_eq!(report.correlation.archive_digest,data);
            assert_eq!(report.correlation.manifest_digest,manifest);
            assert_eq!(report.correlation.journal.review,if engine == Engine::PostgreSql {
                JournalReview::BlockedIndependentEvidence
            } else { JournalReview::BlockedCapture });
        }
    }

    #[test]
    fn custody_declaration_requires_pinned_bytes_and_independent_identity() {
        let f = semantic_fixture(Engine::PostgreSql);
        let (d,bytes,expected) = synthetic_custody(f,Digest([71;32]),Digest([72;32]),Digest([73;32]));
        assert_eq!(custody::verify_declaration(bytes.as_bytes(),&expected).unwrap(),d);
        let mut modified = d; modified.journal_tip = Digest([99;32]);
        let changed = custody::declaration_bytes(&f,modified).unwrap();
        // An internally canonical replacement cannot satisfy the original pin.
        assert!(custody::verify_declaration(changed.as_bytes(),&expected).is_err());
        let mut wrong = expected; wrong.receipt_digest = Digest([0;32]);
        assert!(custody::verify_declaration(bytes.as_bytes(),&wrong).is_err());
        assert!(custody::verify_declaration(b"",&expected).is_err());
        for changed in [
            custody::CustodyDeclaration { custodian:Digest([91;32]),..d },
            custody::CustodyDeclaration { record:Digest([92;32]),..d },
        ] {
            let replacement = custody::declaration_bytes(&f,changed).unwrap();
            let repinned = custody::CustodyExpectation { receipt_digest:sha256(replacement.as_bytes()).unwrap(),..expected };
            // A matching receipt hash is insufficient without the separately
            // retained expected custodian and record identity.
            assert!(custody::verify_declaration(replacement.as_bytes(),&repinned).is_err());
        }
        for absent in [
            custody::CustodyDeclaration { journal_tip:Digest([0;32]),..d },
            custody::CustodyDeclaration { archive_manifest:Digest([0;32]),..d },
            custody::CustodyDeclaration { archive_data:Digest([0;32]),..d }
        ] { assert!(custody::declaration_bytes(&f,absent).is_err()); }
    }

    #[test]
    fn custody_binds_every_fixture_field_and_rejects_noncanonical_receipts() {
        let f = semantic_fixture(Engine::PostgreSql);
        let (d,bytes,expected) = synthetic_custody(f,Digest([71;32]),Digest([72;32]),Digest([73;32]));
        let x = Digest([99;32]);
        for altered in [
            Fixture {run:x,..f}, Fixture {engine:Engine::SqlServer,..f},
            Fixture {candidate_sha:[99;20],..f}, Fixture {lockfile:x,..f},
            Fixture {protocol:x,..f}, Fixture {image:x,..f}, Fixture {instance:x,..f},
            Fixture {version:x,..f}, Fixture {tls_destination:x,..f}, Fixture {certificate_profile:x,..f},
            Fixture {database:x,..f}, Fixture {setup_role:x,..f}, Fixture {dedicated_role:x,..f},
            Fixture {observer_role:x,..f}
        ] {
            let replacement = custody::declaration_bytes(&altered,d).unwrap();
            assert_ne!(replacement,bytes);
            let repinned = custody::CustodyExpectation {receipt_digest:sha256(replacement.as_bytes()).unwrap(),..expected};
            assert!(custody::verify_declaration(replacement.as_bytes(),&repinned).is_err());
        }
        for malformed in [
            bytes.replace("h03-custody-v1","h03-custody-v2"),
            bytes.replace("\n","\r\n"), bytes.trim_end().to_owned(),
            format!("{bytes}extra=unknown\n"),
            bytes.lines().filter(|line|!line.starts_with("record=")).collect::<Vec<_>>().join("\n")+"\n",
            bytes.replace("custodian=","record="),
            format!("{bytes}{}", "x".repeat(2048)),
        ] {
            let repinned = custody::CustodyExpectation {receipt_digest:sha256(malformed.as_bytes()).unwrap(),..expected};
            assert!(custody::verify_declaration(malformed.as_bytes(),&repinned).is_err());
        }
    }

    #[test]
    fn custody_blocks_wrong_tip_manifest_data_and_different_terminal() {
        use custody::{CustodyConsistency,IndependentAuthority};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("custody-original-j"); let ad = t.0.join("custody-original-a");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
        let (d,_,expected) = synthetic_custody(f,tip,manifest,data);
        let verify = |decl: custody::CustodyDeclaration, archive: &Path| {
            let bytes = custody::declaration_bytes(&f,decl).unwrap();
            let pin = custody::CustodyExpectation {receipt_digest:sha256(bytes.as_bytes()).unwrap(),..expected};
            custody::verify_final_custody(bytes.as_bytes(),&pin,&jd,archive)
        };
        assert_eq!(verify(custody::CustodyDeclaration {journal_tip:Digest([98;32]),..d},&ad).unwrap().consistency,
            CustodyConsistency::BlockedJournal);
        assert!(verify(custody::CustodyDeclaration {archive_manifest:Digest([98;32]),..d},&ad).is_err());
        assert_eq!(verify(custody::CustodyDeclaration {archive_data:Digest([98;32]),..d},&ad).unwrap().consistency,
            CustodyConsistency::MismatchedArchiveData);
        let other_j = t.0.join("custody-other-j"); let other_a = t.0.join("custody-other-a");
        let (_,other_manifest) = linked_archives(&other_j,&other_a,&f,99);
        let other_data = sha256(&fs::read(other_a.join(DATA)).unwrap()).unwrap();
        let report = verify(custody::CustodyDeclaration {archive_manifest:other_manifest,archive_data:other_data,..d},&other_a).unwrap();
        assert_eq!(report.consistency,CustodyConsistency::MismatchedTerminal {first_sequence:12});
        assert_eq!(report.independent_authority,IndependentAuthority::NotEstablished);
    }

    #[test]
    fn custody_correspondence_does_not_override_fixture_mismatch_or_partial_journal() {
        use custody::{CustodyConsistency,IndependentAuthority};
        use journal::JournalReview;
        let t = Temp::new(); let mut f = semantic_fixture(Engine::PostgreSql);
        f.version = Digest([99;32]);
        let jd = t.0.join("custody-discrepant-j"); let ad = t.0.join("custody-discrepant-a");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = custody::verify_final_custody(bytes.as_bytes(),&expected,&jd,&ad).unwrap();
        assert_eq!(report.consistency,CustodyConsistency::ConsistentDeclaration);
        assert_eq!(report.correlation.journal.review,JournalReview::BlockedFixtureMismatch);
        assert_eq!(report.independent_authority,IndependentAuthority::NotEstablished);
        let partial = t.0.join("custody-interrupted-j");
        journal::Journal::create(&partial,&f).unwrap();
        let tip = journal::recover(&partial,&f,None).unwrap().tip;
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = custody::verify_final_custody(bytes.as_bytes(),&expected,&partial,&ad).unwrap();
        assert_eq!(report.consistency,CustodyConsistency::BlockedJournal);
        assert_eq!(report.independent_authority,IndependentAuthority::NotEstablished);
    }

    fn assert_offline_authority_blocked(r: &acceptance::OfflineAssessment) {
        use acceptance::{AcceptanceDisposition,Blocker};
        assert_eq!(r.disposition(),AcceptanceDisposition::Blocked);
        for b in [Blocker::NegativeControlsUnverified,Blocker::IndependentCustodyUnverified,
            Blocker::ExperimentalAuthenticityUnverified,Blocker::TimelyWorkerCompletionUnverified,
            Blocker::ExternalAuthorizationUnavailable] {
            assert!(r.blockers().contains(&b),"missing operational block: {b:?}");
        }
    }

    #[test]
    fn acceptance_consistent_dossiers_still_block_both_engines() {
        use acceptance::Blocker; use custody::CustodyConsistency;
        use journal::{JournalReview,SemanticState};
        let t = Temp::new();
        for (i,engine) in [Engine::PostgreSql,Engine::SqlServer].into_iter().enumerate() {
            let f = semantic_fixture(engine);
            let jd = t.0.join(format!("acceptance-j-{i}")); let ad = t.0.join(format!("acceptance-a-{i}"));
            let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
            let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
            let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
            let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
            assert_offline_authority_blocked(&report);
            assert_eq!(report.custody(),Some(CustodyConsistency::ConsistentDeclaration));
            let j = report.journal().unwrap();
            assert_eq!(j.semantic,SemanticState::Complete); assert!(j.expected_tip_matched);
            assert_eq!(j.review,if engine == Engine::PostgreSql {
                JournalReview::BlockedIndependentEvidence
            } else {JournalReview::BlockedCapture});
            assert!(report.blockers().contains(&Blocker::Journal(j.review)));
            assert!(report.blockers().contains(&Blocker::ArchiveEvidenceBlocked));
            let Some(ReviewReadiness::Blocked(findings)) = report.archive() else {panic!("archive cannot pass")};
            for check in ["ordinary-permissions","tls-chain","tls-name","fixture-binding"] {
                assert!(findings.iter().any(|f| f.check == check && f.issue == evidence::Issue::Missing));
            }
            assert!(findings.iter().any(|f| f.check == "control-rejection" && f.issue == evidence::Issue::NotRun));
            if engine == Engine::SqlServer {
                assert!(report.blockers().contains(&Blocker::CaptureFailed));
                for role in [Role::Dedicated,Role::Observer] {
                    assert!(report.blockers().contains(&Blocker::RecordedFailure(role,Failure::CloseUnconfirmed)));
                }
            }
        }
    }

    #[test]
    fn acceptance_missing_or_invalid_custody_cannot_fallback_to_unpinned_bytes() {
        use acceptance::Blocker;
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("acceptance-unpinned-j"); let ad = t.0.join("acceptance-unpinned-a");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        for (receipt,pin,block) in [
            (None,Some(&expected),Blocker::MissingDeclaration),
            (Some(bytes.as_bytes()),None,Blocker::MissingExpectation),
            (Some(b"invalid".as_slice()),Some(&expected),Blocker::InvalidDeclaration)
        ] {
            let report = acceptance::assess_final(receipt,pin,&jd,&ad);
            assert_offline_authority_blocked(&report);
            assert!(report.blockers().contains(&block));
            assert!(report.custody().is_none() && report.journal().is_none() && report.archive().is_none());
        }
    }

    #[test]
    fn acceptance_terminal_with_valid_hashes_but_invalid_semantics_is_blocked() {
        use acceptance::Blocker; use custody::CustodyConsistency;
        use journal::{Journal,JournalState,SemanticState,JournalReview};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("acceptance-invalid-j"); let ad = t.0.join("acceptance-invalid-a");
        let mut j = Journal::create(&jd,&f).unwrap();
        let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,42);
        let mut b = semantic_observe(&mut j,f.engine,Role::Observer,43);
        semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
        a.metadata.as_mut().unwrap().process_id = 44;
        let pair = PairCapture::new(a,b); j.finish(pair.clone()).unwrap();
        let (data,manifest) = persist_pair(&ad,&f,&pair).unwrap().digests();
        let tip = journal::recover(&jd,&f,None).unwrap().tip;
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        let j = report.journal().unwrap();
        assert_eq!(j.structural,JournalState::Terminal); assert!(j.expected_tip_matched);
        assert_eq!(j.semantic,SemanticState::Invalid); assert_eq!(j.first_invalid_event,Some(14));
        assert_eq!(report.custody(),Some(CustodyConsistency::BlockedJournal));
        assert!(report.blockers().contains(&Blocker::JournalSemantics));
        assert!(report.blockers().contains(&Blocker::Journal(JournalReview::BlockedSemantics)));
    }

    #[test]
    fn acceptance_preserves_journal_diagnosis_when_archive_missing_and_suffix_corrupt() {
        use acceptance::Blocker; use journal::{JournalState,JournalReview};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("acceptance-damaged-j"); let ad = t.0.join("acceptance-damaged-a");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let mut paths:Vec<_> = fs::read_dir(&jd).unwrap().map(|e|e.unwrap().path()).collect(); paths.sort();
        fs::write(paths.last().unwrap(),b"damaged suffix").unwrap();
        fs::remove_file(ad.join(MANIFEST)).unwrap();
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        let j = report.journal().unwrap();
        assert_eq!(j.structural,JournalState::Corrupt); assert_eq!(j.valid_events,paths.len()-1);
        assert_eq!(j.review,JournalReview::BlockedStructure); assert!(!j.expected_tip_matched);
        for b in [Blocker::CustodyCorrelationUnavailable,Blocker::ArchiveReadUnavailable,
            Blocker::JournalStructure,Blocker::JournalTipUnverified,Blocker::JournalIncomplete] {
            assert!(report.blockers().contains(&b));
        }
        assert!(report.archive().is_none());
    }

    #[test]
    fn acceptance_fixture_and_capture_blocks_accumulate_and_terminal_mismatch_blocks() {
        use acceptance::Blocker; use custody::CustodyConsistency;
        let t = Temp::new(); let mut f = semantic_fixture(Engine::SqlServer); f.version = Digest([99;32]);
        let jd = t.0.join("acceptance-discrepant-j"); let ad = t.0.join("acceptance-discrepant-a");
        let (tip,manifest) = linked_archives(&jd,&ad,&f,42);
        let data = sha256(&fs::read(ad.join(DATA)).unwrap()).unwrap();
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        assert_eq!(report.custody(),Some(CustodyConsistency::ConsistentDeclaration));
        assert!(report.blockers().contains(&Blocker::FixtureDiscrepant));
        assert!(report.blockers().contains(&Blocker::CaptureFailed));
        assert!(report.blockers().contains(&Blocker::RecordedFailure(Role::Dedicated,Failure::CloseUnconfirmed)));
        let other_j = t.0.join("acceptance-other-j"); let other_a = t.0.join("acceptance-other-a");
        let (_,manifest) = linked_archives(&other_j,&other_a,&f,99);
        let data = sha256(&fs::read(other_a.join(DATA)).unwrap()).unwrap();
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let mismatch = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&other_a);
        assert_offline_authority_blocked(&mismatch);
        assert_eq!(mismatch.custody(),Some(CustodyConsistency::MismatchedTerminal {first_sequence:12}));
        assert!(mismatch.blockers().contains(&Blocker::Custody(CustodyConsistency::MismatchedTerminal {first_sequence:12})));
    }

    #[test]
    fn acceptance_even_a_terminal_written_after_worker_timeout_cannot_prove_timeliness() {
        use acceptance::Blocker; use custody::CustodyConsistency;
        use journal::{Journal,BlockingDisposition,wait_worker,SemanticState};
        use std::sync::mpsc; use std::time::Duration;
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("acceptance-late-j"); let ad = t.0.join("acceptance-late-a");
        let mut j = Journal::create(&jd,&f).unwrap();
        let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,42);
        let mut b = semantic_observe(&mut j,f.engine,Role::Observer,43);
        semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
        let pair = PairCapture::new(a,b);
        let (data,manifest) = persist_pair(&ad,&f,&pair).unwrap().digests();
        let (started_tx,started_rx) = mpsc::channel();
        let (release_tx,release_rx) = mpsc::channel();
        let (done_tx,done_rx) = mpsc::channel();
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let worker = tokio::task::spawn_blocking(move || -> io::Result<()> {
                started_tx.send(()).unwrap(); release_rx.recv().unwrap();
                let result = j.finish(pair).map(|_| ());
                done_tx.send(result.is_ok()).unwrap(); result
            });
            started_rx.recv().unwrap();
            let (result,disposition) = wait_worker(Instant::now()-Duration::from_secs(1),worker).await;
            // Always release the worker before asserting (runtime shutdown
            // must not wait on a worker indefinitely if an assertion fails).
            let pending = done_rx.try_recv();
            release_tx.send(()).unwrap(); let completed = done_rx.recv().unwrap();
            assert!(matches!(pending,Err(mpsc::TryRecvError::Empty)));
            assert!(completed);
            assert_eq!(result.unwrap_err().kind(),io::ErrorKind::TimedOut);
            assert_eq!(disposition,BlockingDisposition::Unconfirmed);
        });
        let tip = journal::recover(&jd,&f,None).unwrap().tip;
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        assert_eq!(report.custody(),Some(CustodyConsistency::ConsistentDeclaration));
        assert_eq!(report.journal().unwrap().semantic,SemanticState::Complete);
        assert!(report.blockers().contains(&Blocker::TimelyWorkerCompletionUnverified));
    }

    #[test]
    fn acceptance_partial_journal_and_wrong_archive_data_remain_separate_blocks() {
        use acceptance::Blocker; use custody::CustodyConsistency;
        use journal::{Journal,JournalReview,SemanticState};
        let t = Temp::new(); let f = semantic_fixture(Engine::PostgreSql);
        let jd = t.0.join("acceptance-partial-j"); let ad = t.0.join("acceptance-partial-a");
        let mut j = Journal::create(&jd,&f).unwrap();
        let mut a = semantic_observe(&mut j,f.engine,Role::Dedicated,42);
        let mut b = semantic_observe(&mut j,f.engine,Role::Observer,43);
        semantic_close(&mut j,&mut a); semantic_close(&mut j,&mut b);
        let pair = PairCapture::new(a,b);
        let (data,manifest) = persist_pair(&ad,&f,&pair).unwrap().digests();
        let tip = journal::recover(&jd,&f,None).unwrap().tip;
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        assert_eq!(report.custody(),Some(CustodyConsistency::BlockedJournal));
        assert_eq!(report.journal().unwrap().semantic,SemanticState::Incomplete);
        assert_eq!(report.journal().unwrap().review,JournalReview::BlockedInterrupted);
        assert!(report.blockers().contains(&Blocker::JournalIncomplete));
        assert!(report.journal().unwrap().expected_tip_matched);
        j.finish(pair).unwrap();
        let tip = journal::recover(&jd,&f,None).unwrap().tip;
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,Digest([99;32]));
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        assert_eq!(report.custody(),Some(CustodyConsistency::MismatchedArchiveData));
        assert!(report.blockers().contains(&Blocker::Custody(CustodyConsistency::MismatchedArchiveData)));
        assert!(report.archive().is_none());
    }

    fn failed_acceptance_dossier(jd: &Path, ad: &Path, f: &Fixture, cause: Failure) -> (Digest,Digest,Digest) {
        use journal::{Journal,Stage};
        let mut j = Journal::create(jd,f).unwrap();
        let r = Role::Dedicated;
        j.phase(r,Stage::Acquire).unwrap(); j.phase(r,Stage::Acquired).unwrap();
        j.phase(r,Stage::Observe).unwrap();
        let m = semantic_metadata(f.engine,r,42);
        j.basic(r,&m).unwrap(); j.phase(r,Stage::Transport).unwrap();
        let mut a = Capture::acquired(f.engine,r); a.record(m,crate::mssql::DATABASE);
        a.failure = Some(cause); j.snapshot(&a).unwrap();
        let b = Capture::not_acquired(f.engine,Role::Observer,Failure::PeerUnavailable);
        j.snapshot(&b).unwrap(); semantic_close(&mut j,&mut a);
        let pair = PairCapture::new(a,b); j.finish(pair.clone()).unwrap();
        let (data,manifest) = persist_pair(ad,f,&pair).unwrap().digests();
        (journal::recover(jd,f,None).unwrap().tip,manifest,data)
    }

    #[test]
    fn acceptance_failed_journal_keeps_individual_causes_when_archive_is_missing_or_invalid() {
        use acceptance::{Blocker,FailureDiagnostic,FailureSource};
        use journal::{EventKind,JournalReview,SemanticState};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        let jd = t.0.join("diagnostic-j"); let ad = t.0.join("diagnostic-a");
        let (tip,manifest,data) = failed_acceptance_dossier(&jd,&ad,&f,Failure::QueryDeadline);
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        let assess = || acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        let full = assess(); assert_offline_authority_blocked(&full);
        let j = full.typed_journal().unwrap();
        assert_eq!(j.report.semantic,SemanticState::Complete); assert!(j.report.expected_tip_matched);
        assert_eq!(j.events.len(),11);
        let EventKind::Snapshot { role:Role::Dedicated,observation,.. } = j.events[6].kind else {panic!("missing dedicated failure")};
        assert_archive_value(observation.failure,Some(Failure::QueryDeadline),&f,j.events[6].source.file_digest,1);
        assert_eq!(observation.session.transport_encrypted,Observed::Unavailable);
        // Expected causes, event ordinals and field sequence are fixed by
        // the synthetic scenario, not inferred from the evaluated report.
        let mut expected_journal = Vec::new();
        for (role,cause,ordinal,sequence) in [
            (Role::Dedicated,Failure::QueryDeadline,7,1),
            (Role::Observer,Failure::PeerUnavailable,8,1),
            (Role::Dedicated,Failure::QueryDeadline,10,1),
            (Role::Dedicated,Failure::QueryDeadline,11,1),
            (Role::Observer,Failure::PeerUnavailable,11,20),
        ] {
            let event = j.events[ordinal-1].source;
            let file = sha256(&fs::read(jd.join(format!("event-{ordinal:06}.v2"))).unwrap()).unwrap();
            assert_eq!(event.event_sequence,ordinal); assert_eq!(event.file_digest,file);
            let reference = EvidenceRef {run:f.run,engine:f.engine,file,sequence};
            expected_journal.push(FailureDiagnostic {role,cause,reference,
                source:FailureSource::Journal {event,expected_tip_matched:true}});
        }
        let mut expected_full = expected_journal.clone();
        for (role,cause,sequence) in [(Role::Dedicated,Failure::QueryDeadline,1),
            (Role::Observer,Failure::PeerUnavailable,20)] {
            expected_full.push(FailureDiagnostic {role,cause,
                reference: EvidenceRef {run:f.run,engine:f.engine,file:data,sequence},
                source:FailureSource::Archive {manifest_digest:manifest,data_digest:data,declared_data_matched:true}});
        }
        assert_eq!(full.failure_diagnostics(),expected_full.as_slice());
        assert_eq!(full.blockers().iter().filter(|b| **b==Blocker::RecordedFailure(Role::Dedicated,Failure::QueryDeadline)).count(),1);
        let original = fs::read(ad.join(MANIFEST)).unwrap();
        for missing in [true,false] {
            if missing {fs::remove_file(ad.join(MANIFEST)).unwrap();}
            else {fs::write(ad.join(MANIFEST),b"invalid manifest").unwrap();}
            let report = assess(); assert_offline_authority_blocked(&report);
            assert_eq!(report.journal().unwrap().review,JournalReview::BlockedCapture);
            assert_eq!(report.typed_journal().unwrap().events,j.events);
            assert_eq!(report.failure_diagnostics(),expected_journal.as_slice());
            assert!(report.archive_diagnostic().is_none() && report.archive().is_none());
            assert!(report.custody_report().is_none());
            for b in [Blocker::CustodyCorrelationUnavailable,Blocker::ArchiveReadUnavailable,Blocker::CaptureFailed,
                Blocker::RecordedFailure(Role::Dedicated,Failure::QueryDeadline),Blocker::RecordedFailure(Role::Observer,Failure::PeerUnavailable)] {
                assert!(report.blockers().contains(&b));
            }
        }
        fs::write(ad.join(MANIFEST),original).unwrap();
        assert_eq!(assess().failure_diagnostics(),expected_full.as_slice());
    }

    #[test]
    fn acceptance_corrupt_suffix_preserves_causal_failure_references_without_tip_confirmation() {
        use acceptance::{Blocker,FailureSource}; use journal::JournalState;
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        let jd = t.0.join("diagnostic-corrupt-j"); let ad = t.0.join("diagnostic-corrupt-a");
        let (tip,manifest,data) = failed_acceptance_dossier(&jd,&ad,&f,Failure::MetadataUnavailable);
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,data);
        fs::write(jd.join("event-000011.v2"),b"corrupt terminal").unwrap();
        fs::remove_file(ad.join(MANIFEST)).unwrap();
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&ad);
        assert_offline_authority_blocked(&report);
        let typed = report.typed_journal().unwrap();
        assert_eq!(typed.report.structural,JournalState::Corrupt);
        assert_eq!(typed.events.len(),10); assert!(!typed.report.expected_tip_matched);
        assert!(report.blockers().contains(&Blocker::JournalTipUnverified));
        assert!(report.blockers().contains(&Blocker::JournalStructure));
        assert!(report.blockers().contains(&Blocker::RecordedFailure(Role::Dedicated,Failure::MetadataUnavailable)));
        assert!(report.blockers().contains(&Blocker::RecordedFailure(Role::Observer,Failure::PeerUnavailable)));
        let diagnostics = report.failure_diagnostics();
        assert_eq!(diagnostics.len(),3);
        for (d,(ordinal,role,cause)) in diagnostics.iter().zip([
            (7,Role::Dedicated,Failure::MetadataUnavailable),
            (8,Role::Observer,Failure::PeerUnavailable),
            (10,Role::Dedicated,Failure::MetadataUnavailable)
        ]) {
            assert_eq!(d.role,role); assert_eq!(d.cause,cause);
            let FailureSource::Journal {event,expected_tip_matched} = d.source else {panic!("not journal evidence")};
            assert!(!expected_tip_matched); assert_eq!(event.event_sequence,ordinal);
            assert_eq!(event,typed.events[ordinal-1].source); assert_eq!(d.reference.sequence,1);
            assert_eq!(d.reference.file,sha256(&fs::read(jd.join(format!("event-{ordinal:06}.v2"))).unwrap()).unwrap());
            assert_eq!(d.reference.run,f.run); assert_eq!(d.reference.engine,f.engine);
        }
        assert!(report.archive_diagnostic().is_none());
    }

    #[test]
    fn acceptance_simultaneous_data_and_terminal_discrepancies_retain_both_reports_and_sources() {
        use acceptance::{Blocker,FailureSource}; use custody::CustodyConsistency;
        use journal::{CorrelationState,JournalReview};
        let t = Temp::new(); let f = semantic_fixture(Engine::SqlServer);
        let jd = t.0.join("diagnostic-main-j"); let ad = t.0.join("diagnostic-main-a");
        let (tip,_,_) = failed_acceptance_dossier(&jd,&ad,&f,Failure::QueryDeadline);
        let other_j = t.0.join("diagnostic-other-j"); let other_a = t.0.join("diagnostic-other-a");
        let (_,manifest,data) = failed_acceptance_dossier(&other_j,&other_a,&f,Failure::MetadataUnavailable);
        let wrong_data = Digest([99;32]); assert_ne!(wrong_data,data);
        let (_,bytes,expected) = synthetic_custody(f,tip,manifest,wrong_data);
        let report = acceptance::assess_final(Some(bytes.as_bytes()),Some(&expected),&jd,&other_a);
        assert_offline_authority_blocked(&report);
        assert_eq!(report.custody(),Some(CustodyConsistency::MismatchedArchiveData));
        let c = report.custody_report().unwrap();
        assert_eq!(c.correlation.state,CorrelationState::Mismatch {first_sequence:1});
        assert_eq!(c.correlation.archive_digest,data); assert_eq!(c.correlation.manifest_digest,manifest);
        assert_eq!(c.correlation.journal_tip,tip); assert_eq!(c.declaration.archive_data,wrong_data);
        assert_eq!(c.correlation.journal.review,JournalReview::BlockedCapture);
        assert_eq!(report.typed_journal().unwrap().report,c.correlation.journal);
        for b in [Blocker::Custody(CustodyConsistency::MismatchedArchiveData),
            Blocker::Correlation(CorrelationState::Mismatch {first_sequence:1}),
            Blocker::RecordedFailure(Role::Dedicated,Failure::QueryDeadline),
            Blocker::RecordedFailure(Role::Dedicated,Failure::MetadataUnavailable)] {
            assert!(report.blockers().contains(&b));
        }
        assert!(report.archive().is_none()); // no acceptance of the contradictory data digest
        let restored = report.archive_diagnostic().unwrap(); assert_eq!(restored.data_digest,data);
        assert_archive_value(restored.dedicated.failure,Some(Failure::MetadataUnavailable),&f,data,1);
        let diagnostics = report.failure_diagnostics();
        assert_eq!(diagnostics.len(),7);
        assert!(diagnostics.iter().any(|d| d.role==Role::Dedicated && d.cause==Failure::QueryDeadline
            && matches!(d.source,FailureSource::Journal {event,expected_tip_matched:true}
                if event.event_sequence==7 && d.reference.file==event.file_digest && d.reference.sequence==1)));
        assert!(diagnostics.iter().any(|d| d.role==Role::Dedicated && d.cause==Failure::MetadataUnavailable
            && d.reference==EvidenceRef {run:f.run,engine:f.engine,file:data,sequence:1}
            && d.source==FailureSource::Archive {manifest_digest:manifest,data_digest:data,declared_data_matched:false}));
        assert!(!diagnostics.iter().any(|d| d.cause==Failure::MetadataUnavailable && matches!(d.source,FailureSource::Journal {..})));
    }

    #[test]
    fn supervised_cancel_wait_before_acquisition_retains_join_handle() {
        use super::supervision::{OwnerSupervisor, OwnerJoinError};
        use futures::channel::oneshot;
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let (started, ready) = oneshot::channel();
            let (resume, proceed) = oneshot::channel();
            let mut owner = OwnerSupervisor::start(move |cancel| async move {
                started.send(()).unwrap();
                proceed.await.unwrap();
                // Synthetic acquisition boundary, no socket or driver.
                if cancel.requested() { 0 } else { 1 }
            });
            ready.await.unwrap();
            {
                let mut wait = Box::pin(owner.wait());
                assert!(futures::poll!(wait.as_mut()).is_pending());
            }
            assert!(owner.retains_handle());
            assert!(owner.cancellation_requested());
            resume.send(()).unwrap();
            assert_eq!(owner.wait().await.unwrap(), 0);
            assert!(!owner.retains_handle());
            assert_eq!(owner.wait().await, Err(OwnerJoinError::AlreadyJoined));
        });
    }

    #[test]
    fn supervised_cancel_during_observation_keeps_owner_and_original_failure() {
        use super::supervision::OwnerSupervisor;
        use super::journal::{Journal, Settlement, PrimaryCause, JournalState};
        use futures::channel::oneshot;
        let t = Temp::new(); let f = fixture(); let directory = t.0.join("journal");
        let journal = Journal::create(&directory, &f).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let (started, ready) = oneshot::channel();
            let (resume, proceed) = oneshot::channel();
            let mut supervisor = OwnerSupervisor::start(move |cancel| async move {
                let mut journal = journal;
                let mut first = Capture::acquired(f.engine, Role::Dedicated);
                let second = Capture::not_acquired(f.engine, Role::Observer, Failure::PeerUnavailable);
                let owner = Box::new(17);
                started.send(()).unwrap();
                proceed.await.unwrap();
                first.failure = Some(Failure::QueryDeadline);
                assert!(cancel.requested());
                journal.retire();
                let mut settlement = Settlement::new(&first, &second, Ok(()));
                settlement.close_cancelled_owned(Some(owner), &mut first, |resource| async move {
                    assert_eq!(*resource, 17);
                    TransportDisposition::Unconfirmed
                }).await;
                assert!(journal.require_new(f.engine).is_err());
                settlement.cancelled(&journal, &first, &second)
            });
            ready.await.unwrap();
            {
                let mut wait = Box::pin(supervisor.wait());
                assert!(futures::poll!(wait.as_mut()).is_pending());
            }
            assert!(supervisor.retains_handle());
            resume.send(()).unwrap();
            let result = supervisor.wait().await.unwrap();
            assert_eq!(result.primary, Some(PrimaryCause::Capture(Role::Dedicated, Failure::QueryDeadline)));
            assert_eq!(result.persistence, None);
            assert_eq!(result.dedicated.local, Some(LocalDisposition::Released));
            assert_eq!(result.dedicated.transport, Some(TransportDisposition::Unconfirmed));
            assert_eq!(result.observer.local, None);
            assert_eq!(result.observer.transport, None);
            let recovered = super::journal::recover(&directory, &f, None).unwrap();
            assert_eq!(recovered.state, JournalState::Interrupted);
            assert_eq!(recovered.records.len(), 1);
        });
    }

    #[test]
    fn supervised_cancel_during_first_close_still_disposes_second_owner() {
        use super::supervision::OwnerSupervisor;
        use super::journal::{Journal, Settlement, PrimaryCause};
        use futures::channel::oneshot;
        let t = Temp::new(); let f = fixture();
        let mut journal = Journal::create(&t.0.join("journal"), &f).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let (started, ready) = oneshot::channel();
            let (resume, proceed) = oneshot::channel();
            let (closed, done) = oneshot::channel();
            let mut supervisor = OwnerSupervisor::start(move |cancel| async move {
                let mut first = Capture::acquired(f.engine, Role::Dedicated);
                let mut second = Capture::acquired(f.engine, Role::Observer);
                let mut settlement = Settlement::new(&first, &second, Err(io::Error::new(io::ErrorKind::Other, "synthetic")));
                settlement.close_owned(&mut journal, Some(Box::new(1)), &mut first, |resource| async move {
                    started.send(()).unwrap();
                    proceed.await.unwrap();
                    assert_eq!(*resource, 1);
                    TransportDisposition::ClosedObserved
                }).await;
                assert!(cancel.requested());
                journal.retire();
                settlement.close_cancelled_owned(Some(Box::new(2)), &mut second, |resource| async move {
                    assert_eq!(*resource, 2);
                    closed.send(()).unwrap();
                    TransportDisposition::Unconfirmed
                }).await;
                settlement.cancelled(&journal, &first, &second)
            });
            ready.await.unwrap();
            {
                let mut wait = Box::pin(supervisor.wait());
                assert!(futures::poll!(wait.as_mut()).is_pending());
            }
            assert!(supervisor.retains_handle());
            resume.send(()).unwrap();
            done.await.unwrap();
            let result = supervisor.wait().await.unwrap();
            assert_eq!(result.primary, Some(PrimaryCause::Persistence));
            assert_eq!(result.persistence, Some(io::ErrorKind::Other));
            assert_eq!(result.dedicated.local, Some(LocalDisposition::Released));
            assert_eq!(result.dedicated.transport, Some(TransportDisposition::ClosedObserved));
            assert_eq!(result.observer.local, Some(LocalDisposition::Released));
            assert_eq!(result.observer.transport, Some(TransportDisposition::Unconfirmed));
        });
    }

    #[test]
    fn supervised_normal_join_and_panic_do_not_fabricate_dispositions() {
        use super::supervision::{OwnerSupervisor, OwnerJoinError};
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let mut normal = OwnerSupervisor::start(|cancel| async move { cancel.requested() });
            assert!(!normal.wait().await.unwrap());
            assert!(!normal.cancellation_requested());
            assert!(!normal.retains_handle());
            let mut cancelled = OwnerSupervisor::start(|cancel| async move { cancel.requested() });
            cancelled.request_cancel();
            assert!(cancelled.wait().await.unwrap());
            let mut panicked = OwnerSupervisor::start(|_| async move { panic!("synthetic owner panic"); });
            assert_eq!(panicked.wait().await, Err(OwnerJoinError::Panicked));
            assert!(!panicked.retains_handle());
        });
    }

    #[test]
    fn operation_deadline_before_poll_does_not_start_future() {
        use super::operations::{attempt, Attempt, AttemptState};
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let mut state = AttemptState::NotReached;
            let called = Cell::new(false);
            let result = attempt(&mut state, Instant::now(), None, async {
                called.set(true); Ok(7)
            }).await;
            assert!(matches!(result, Attempt::Deadline));
            assert_eq!(state, AttemptState::DeadlineBeforePoll);
            assert!(!called.get());
        });
    }

    #[test]
    fn operation_cancel_before_second_acquisition_stage_never_polls_it() {
        use super::operations::{attempt, Attempt, AttemptState};
        use super::supervision::OwnerSupervisor;
        use futures::channel::oneshot;
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let (started, ready) = oneshot::channel();
            let (resume, proceed) = oneshot::channel();
            let mut owner = OwnerSupervisor::start(move |cancel| async move {
                let deadline = Instant::now() + std::time::Duration::from_secs(60);
                let mut first = AttemptState::NotReached;
                let result = attempt(&mut first, deadline, Some(&cancel), async {
                    started.send(()).unwrap();
                    proceed.await.unwrap();
                    Ok(1)
                }).await;
                assert!(matches!(result, Attempt::Returned(Ok(1))));
                let mut second = AttemptState::NotReached;
                let result = attempt(&mut second, deadline, Some(&cancel), async {
                    panic!("second stage must not be polled");
                    #[allow(unreachable_code)]
                    Ok(2)
                }).await;
                assert!(matches!(result, Attempt::Cancelled));
                (first, second)
            });
            ready.await.unwrap();
            owner.request_cancel();
            resume.send(()).unwrap();
            assert_eq!(owner.wait().await.unwrap(), (AttemptState::ReturnedOk, AttemptState::CancelledBeforePoll));
        });
    }

    #[test]
    fn operation_pending_drop_is_not_remote_termination() {
        use super::operations::{attempt, AttemptState};
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let mut state = AttemptState::NotReached;
            let polled = Cell::new(false);
            {
                let mut task = Box::pin(attempt(&mut state, Instant::now() + std::time::Duration::from_secs(60),
                    None, async { polled.set(true); std::future::pending::<Result<(), Failure>>().await }));
                assert!(futures::poll!(task.as_mut()).is_pending());
            }
            assert!(polled.get());
            assert_eq!(state, AttemptState::StartedUnconfirmed);
        });
    }

    #[test]
    fn operation_late_owner_is_retained_and_late_observation_rejected() {
        use super::operations::{attempt_with_clock, Acquisition, AttemptState};
        use super::journal::{Journal, Settlement, PrimaryCause, JournalState};
        let t = Temp::new(); let f = fixture(); let directory = t.0.join("journal");
        let mut journal = Journal::create(&directory, &f).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let start = Instant::now();
            let deadline = start + std::time::Duration::from_secs(60);
            let now = Cell::new(start);
            let mut state = AttemptState::NotReached;
            let result = attempt_with_clock(&mut state, deadline, None, async {
                now.set(deadline); Ok(Box::new(19))
            }, || now.get()).await;
            assert_eq!(state, AttemptState::ReturnedLateOk);
            let Acquisition::Acquired { owner, late: true } = Acquisition::from_driver(result)
                else { panic!("late owner lost"); };
            let mut first = Capture::acquired(f.engine, Role::Dedicated);
            first.failure = Some(Failure::ConnectDeadline);
            let second = Capture::not_acquired(f.engine, Role::Observer, Failure::PeerUnavailable);
            journal.retire();
            let mut settlement = Settlement::new(&first, &second, Ok(()));
            settlement.close_cancelled_owned(Some(owner), &mut first, |owner| async move {
                assert_eq!(*owner, 19);
                TransportDisposition::Unconfirmed
            }).await;
            let result = settlement.cancelled(&journal, &first, &second);
            assert_eq!(result.primary, Some(PrimaryCause::Capture(Role::Dedicated, Failure::ConnectDeadline)));
            assert_eq!(result.dedicated.local, Some(LocalDisposition::Released));
            assert_eq!(result.dedicated.transport, Some(TransportDisposition::Unconfirmed));
            assert_eq!(super::journal::recover(&directory, &f, None).unwrap().state, JournalState::Interrupted);
            now.set(start);
            let mut state = AttemptState::NotReached;
            let result = attempt_with_clock(&mut state, deadline, None, async {
                now.set(deadline); Ok(17)
            }, || now.get()).await;
            assert_eq!(state, AttemptState::ReturnedLateOk);
            assert_eq!(result.observation(Failure::QueryDeadline), Err(Failure::QueryDeadline));
        });
    }

    #[test]
    fn operation_error_and_late_error_remain_distinct_from_deadline() {
        use super::operations::{attempt_with_clock, AttemptState};
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let start = Instant::now();
            let deadline = start + std::time::Duration::from_secs(60);
            let now = Cell::new(start);
            let mut state = AttemptState::NotReached;
            let result = attempt_with_clock(&mut state, deadline, None, async {
                Err::<(), _>(Failure::MetadataUnavailable)
            }, || now.get()).await;
            assert_eq!(result.observation(Failure::QueryDeadline), Err(Failure::MetadataUnavailable));
            assert_eq!(state, AttemptState::ReturnedError(Failure::MetadataUnavailable));
            state = AttemptState::NotReached;
            let result = attempt_with_clock(&mut state, deadline, None, async {
                now.set(deadline); Err::<(), _>(Failure::MetadataUnavailable)
            }, || now.get()).await;
            assert_eq!(result.observation(Failure::QueryDeadline), Err(Failure::QueryDeadline));
            assert_eq!(state, AttemptState::ReturnedLateError(Failure::MetadataUnavailable));
        });
    }

    #[test]
    fn traced_terminal_records_failure_or_skip_without_claiming_completion() {
        use super::operations::TerminalAttempt;
        use super::journal::{Journal, Settlement, BlockingDisposition};
        let t = Temp::new(); let f = fixture();
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let mut journal = Journal::create(&t.0.join("skip"), &f).unwrap();
            let p = pair();
            let mut terminal = TerminalAttempt::NotAttempted;
            let settlement = Settlement::new(&p.dedicated, &p.observer, Err(io::Error::new(io::ErrorKind::Other,"synthetic")));
            assert!(settlement.finish_traced(&mut journal, p.dedicated, p.observer, &mut terminal).await.is_err());
            assert_eq!(terminal, TerminalAttempt::NotAttempted);
            let mut journal = Journal::create(&t.0.join("expired"), &f).unwrap();
            journal.test_budget(crate::capture::Budget::ending_at(Instant::now()));
            let p = pair();
            let settlement = Settlement::new(&p.dedicated, &p.observer, Ok(()));
            assert!(settlement.finish_traced(&mut journal, p.dedicated, p.observer, &mut terminal).await.is_err());
            assert_eq!(terminal, TerminalAttempt::Failed { kind: io::ErrorKind::TimedOut, work: BlockingDisposition::NotStarted });
        });
    }

    #[test]
    fn traced_terminal_success_does_not_erase_concurrent_cancel_signal() {
        use super::operations::{Progress, TerminalAttempt};
        use super::journal::{Journal, Settlement, JournalState};
        use super::supervision::OwnerSupervisor;
        use futures::channel::oneshot;
        let t = Temp::new(); let f = fixture(); let directory = t.0.join("journal");
        let mut journal = Journal::create(&directory, &f).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let (returned, ready) = oneshot::channel();
            let (resume, proceed) = oneshot::channel();
            let mut owner = OwnerSupervisor::start(move |cancel| async move {
                let mut progress = Progress::default();
                let p = pair();
                let settlement = Settlement::new(&p.dedicated, &p.observer, Ok(()));
                assert!(settlement.finish_traced(&mut journal, p.dedicated, p.observer, &mut progress.terminal).await.is_ok());
                returned.send(()).unwrap();
                proceed.await.unwrap();
                progress.observe_owner_return(&cancel, &mut journal);
                progress
            });
            ready.await.unwrap();
            owner.request_cancel();
            resume.send(()).unwrap();
            let progress = owner.wait().await.unwrap();
            assert_eq!(progress.terminal, TerminalAttempt::ReturnedOk);
            assert!(progress.cancellation_at_owner_return);
            assert_eq!(super::journal::recover(&directory, &f, None).unwrap().state, JournalState::Terminal);
        });
    }

    fn exceptional_fixture_run(f: &Fixture) -> (super::supervision::CaptureRun, super::operations::Progress) {
        use super::operations::{AttemptState, Progress, TerminalAttempt};
        use super::supervision::CaptureRun;
        use super::journal::{CancelledCapture, PrimaryCause, Outcome, BlockingDisposition};
        let result=CaptureRun::Cancelled(CancelledCapture {
            primary:Some(PrimaryCause::Capture(Role::Dedicated,Failure::QueryDeadline)),
            persistence:Some(io::ErrorKind::InvalidData),persistence_work:BlockingDisposition::Unconfirmed,
            dedicated:Outcome{failure:Some(Failure::QueryDeadline),local:Some(LocalDisposition::Released),
                transport:Some(TransportDisposition::Unconfirmed)},
            observer:Outcome{failure:Some(Failure::PeerUnavailable),local:None,transport:None},
        });
        let mut progress=Progress::default();
        progress.dedicated.driver_connect=AttemptState::ReturnedOk;
        progress.dedicated.basic_observation=AttemptState::ReturnedLateError(Failure::MetadataUnavailable);
        progress.dedicated.local_released=true;
        if f.engine==Engine::PostgreSql {progress.dedicated.transport_wait=AttemptState::StartedUnconfirmed;}
        progress.terminal=TerminalAttempt::NotAttempted;
        progress.cancellation_at_owner_return=true;
        (result,progress)
    }

    #[test]
    fn exceptional_report_round_trips_both_engines_without_mutating_journal() {
        use super::exceptional::{self,WriteDisposition,AnchorMatch};
        use super::journal::{Journal,JournalState,Stage};
        let t=Temp::new();
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            for e in [Engine::PostgreSql,Engine::SqlServer] {
                let mut f=fixture(); f.engine=e;
                let directory=t.0.join(engine(e));
                let mut j=Journal::create(&directory,&f).unwrap();
                j.phase(Role::Dedicated,Stage::Acquire).unwrap();
                j.test_budget(crate::capture::Budget::new());
                j.retire();
                let before=super::journal::recover(&directory,&f,None).unwrap();
                let (result,progress)=exceptional_fixture_run(&f);
                let path=j.diagnostic_path().unwrap();
                let WriteDisposition::Written{digest}=exceptional::persist(&j,&result,&progress).await
                    else {panic!("diagnostic not written");};
                drop(j);drop(result);drop(progress);
                let report=exceptional::verify(&path,&directory,&f,digest).unwrap();
                assert_eq!(report.anchor_match,AnchorMatch::ExactStructuralPrefix);
                assert_eq!(report.anchor.sequence,2);
                assert!(report.anchor.retired);
                for (k,v) in [("completion","cancelled"),("primary","dedicated:query-deadline"),
                    ("persistence-error","invalid-data"),("persistence-work","unconfirmed"),
                    ("terminal","not-attempted"),("cancel-at-owner-return","true"),
                    ("dedicated.basic-observation","returned-late-error:metadata-unavailable"),
                    ("dedicated.local","released"),("dedicated.transport","unconfirmed"),
                    ("observer.failure","peer-unavailable"),("observer.driver-connect","not-reached"),
                    ("observer.local","unavailable")] {
                    let (value,reference)=report.field(k).unwrap();
                    assert_eq!(value,v);
                    exceptional::verify_reference(&path,&directory,&f,digest,&reference,k,v).unwrap();
                }
                let after=super::journal::recover(&directory,&f,None).unwrap();
                assert_eq!(after.state,JournalState::Interrupted);
                assert_eq!(after.records,before.records);assert_eq!(after.tip,before.tip);
            }
        });
    }

    #[test]
    fn exceptional_report_requires_pinned_digest_fixture_and_canonical_fields() {
        use super::exceptional::{self,WriteDisposition};
        use super::journal::Journal;
        let t=Temp::new();let f=fixture();let directory=t.0.join("j");
        let mut j=Journal::create(&directory,&f).unwrap();
        j.test_budget(crate::capture::Budget::new());j.retire();
        let (result,progress)=exceptional_fixture_run(&f);
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let WriteDisposition::Written{digest}=rt.block_on(exceptional::persist(&j,&result,&progress))
            else {panic!("diagnostic not written");};
        let path=j.diagnostic_path().unwrap();let file=path.join("exceptional.v1");
        let original=fs::read(&file).unwrap();
        assert!(exceptional::verify(&path,&directory,&f,Digest([0;32])).is_err());
        let mut wrong=f;wrong.instance=Digest([99;32]);
        assert!(exceptional::verify(&path,&directory,&wrong,digest).is_err());
        let report=exceptional::verify(&path,&directory,&f,digest).unwrap();
        let (_,mut reference)=report.field("primary").unwrap();reference.sequence+=1;
        assert!(exceptional::verify_reference(&path,&directory,&f,digest,&reference,"primary","dedicated:query-deadline").is_err());
        let text=String::from_utf8(original.clone()).unwrap();
        for changed in [text.replace("returned-late-error:metadata-unavailable","returned-late-error:invented"),
            text.replace("journal-sequence\t1","journal-sequence\t01"),text.replace("terminal\tnot-attempted","terminal\tfailed"),
            format!("{text}37\tunexpected\tfield\n"),text.replace('\n',"\r\n")] {
            fs::write(&file,changed.as_bytes()).unwrap();
            assert!(exceptional::verify(&path,&directory,&f,digest).is_err());
            assert!(exceptional::verify(&path,&directory,&f,sha256(changed.as_bytes()).unwrap()).is_err());
        }
        let other_tip=text.replace(&hex(&report.anchor.tip.0),&hex(&[77;32]));
        fs::write(&file,other_tip.as_bytes()).unwrap();
        let alternate=exceptional::verify(&path,&directory,&f,sha256(other_tip.as_bytes()).unwrap()).unwrap();
        assert_eq!(alternate.anchor_match,exceptional::AnchorMatch::NotVerified);
        fs::write(&file,original).unwrap();assert!(exceptional::verify(&path,&directory,&f,digest).is_ok());
    }

    #[test]
    fn exceptional_anchor_distinguishes_late_suffix_corruption_and_missing_prefix() {
        use super::exceptional::{self,WriteDisposition,AnchorMatch};
        use super::journal::{Journal,Stage};
        let t=Temp::new();let f=fixture();let directory=t.0.join("j");
        let mut j=Journal::create(&directory,&f).unwrap();j.test_budget(crate::capture::Budget::new());
        let mut later=j.clone();j.retire();
        let (result,progress)=exceptional_fixture_run(&f);
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let WriteDisposition::Written{digest}=rt.block_on(exceptional::persist(&j,&result,&progress))
            else {panic!("diagnostic not written");};
        let path=j.diagnostic_path().unwrap();
        later.phase(Role::Dedicated,Stage::Acquire).unwrap();
        assert_eq!(exceptional::verify(&path,&directory,&f,digest).unwrap().anchor_match,AnchorMatch::PrefixWithSuffix);
        fs::write(directory.join("event-000002.v2"),b"corrupt").unwrap();
        assert_eq!(exceptional::verify(&path,&directory,&f,digest).unwrap().anchor_match,AnchorMatch::PrefixWithCorruption);
        fs::write(directory.join("event-000001.v2"),b"corrupt").unwrap();
        let report=exceptional::verify(&path,&directory,&f,digest).unwrap();
        assert_eq!(report.anchor_match,AnchorMatch::NotVerified);
        assert_eq!(report.field("primary").unwrap().0,"dedicated:query-deadline");
        assert_eq!(exceptional::verify(&path,&t.0.join("missing"),&f,digest).unwrap().anchor_match,AnchorMatch::Unavailable);
    }

    #[test]
    fn exceptional_persistence_deadline_and_existing_destination_preserve_original() {
        use super::exceptional::{self,WriteDisposition};
        use super::journal::{Journal,BlockingDisposition};
        let t=Temp::new();let f=fixture();let directory=t.0.join("j");
        let mut j=Journal::create(&directory,&f).unwrap();j.retire();
        let (result,progress)=exceptional_fixture_run(&f);
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            j.test_budget(crate::capture::Budget::ending_at(Instant::now()));
            let path=j.diagnostic_path().unwrap();
            assert_eq!(exceptional::persist(&j,&result,&progress).await,
                WriteDisposition::Failed{kind:io::ErrorKind::TimedOut,work:BlockingDisposition::NotStarted});
            assert!(!path.exists());
            j.test_budget(crate::capture::Budget::new());
            let WriteDisposition::Written{digest}=exceptional::persist(&j,&result,&progress).await
                else {panic!("diagnostic not written");};
            assert_eq!(exceptional::persist(&j,&result,&progress).await,
                WriteDisposition::Failed{kind:io::ErrorKind::AlreadyExists,work:BlockingDisposition::Joined});
            assert!(exceptional::verify(&path,&directory,&f,digest).is_ok());
            assert!(matches!(result,super::supervision::CaptureRun::Cancelled(_)));
        });
    }

    #[test]
    fn exceptional_pair_returned_with_failure_does_not_fabricate_primary_or_terminal() {
        use super::exceptional::{self,WriteDisposition};
        use super::journal::Journal;
        use super::supervision::CaptureRun;
        use super::operations::Progress;
        let t=Temp::new();let f=fixture();let directory=t.0.join("j");
        let mut j=Journal::create(&directory,&f).unwrap();j.test_budget(crate::capture::Budget::new());
        let result=CaptureRun::Finished(Ok(pair()));
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let WriteDisposition::Written{digest}=rt.block_on(exceptional::persist(&j,&result,&Progress::default()))
            else {panic!("diagnostic not written");};
        let r=exceptional::verify(&j.diagnostic_path().unwrap(),&directory,&f,digest).unwrap();
        assert_eq!(r.field("completion").unwrap().0,"pair-returned");
        assert_eq!(r.field("primary").unwrap().0,"unavailable");
        assert_eq!(r.field("terminal").unwrap().0,"not-attempted");
        assert_eq!(r.field("dedicated.failure").unwrap().0,"metadata-unavailable");
        assert_eq!(r.field("dedicated.transport").unwrap().0,"unconfirmed");
    }

    #[test]
    fn exceptional_report_not_required_and_missing_budget_are_distinct() {
        use super::exceptional::{self,WriteDisposition};
        use super::journal::{Journal,BlockingDisposition};
        use super::supervision::CaptureRun;
        use super::operations::Progress;
        let t=Temp::new();let f=fixture();let directory=t.0.join("j");
        let j=Journal::create(&directory,&f).unwrap();
        let mut a=Capture::acquired(f.engine,Role::Dedicated);
        let mut b=Capture::acquired(f.engine,Role::Observer);
        a.finish(TransportDisposition::ClosedObserved);b.finish(TransportDisposition::ClosedObserved);
        let local=CaptureRun::Finished(Ok(PairCapture::new(a,b)));
        let rt=tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            assert_eq!(exceptional::persist(&j,&local,&Progress::default()).await,WriteDisposition::NotRequired);
            let (result,progress)=exceptional_fixture_run(&f);
            assert_eq!(exceptional::persist(&j,&result,&progress).await,
                WriteDisposition::Failed{kind:io::ErrorKind::InvalidInput,work:BlockingDisposition::NotStarted});
            assert!(!j.diagnostic_path().unwrap().exists());
        });
    }
}
