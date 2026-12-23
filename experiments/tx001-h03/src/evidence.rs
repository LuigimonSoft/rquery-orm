//! Offline H03 evidence policy. This module cannot acquire a connection or execute SQL.
#![allow(dead_code)]

pub(crate) const CONNECT_SECONDS: u64 = 15;
pub(crate) const QUERY_SECONDS: u64 = 5;
pub(crate) const CLOSE_SECONDS: u64 = 10;
pub(crate) const GLOBAL_SECONDS: u64 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Disposition { Pass, Fail, Blocked, NotRun }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Engine { PostgreSql, SqlServer }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Digest(pub [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EvidenceRef {
    pub run: Digest,
    pub engine: Engine,
    pub file: Digest,
    pub sequence: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Observed<T> {
    Recorded { value: T, evidence: EvidenceRef },
    Unavailable,
    NotRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fixture {
    pub run: Digest,
    pub engine: Engine,
    pub image: Digest,
    pub instance: Digest,
    pub candidate_sha: [u8; 20],
    pub lockfile: Digest,
    pub protocol: Digest,
    pub version: Digest,
    pub tls_destination: Digest,
    pub certificate_profile: Digest,
    pub database: Digest,
    pub setup_role: Digest,
    pub dedicated_role: Digest,
    pub observer_role: Digest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionIdentity {
    pub process_id: u64,
    pub lifetime: Digest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Isolation { ReadCommitted, Other }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransportDisposition { ClosedObserved, Unconfirmed }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalDisposition { Released, Unconfirmed }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Session {
    pub role: Observed<Digest>,
    pub ordinary_permissions: Observed<bool>,
    pub fixture_binding: Observed<Digest>,
    pub server_version: Observed<Digest>,
    pub tls_destination: Observed<Digest>,
    pub certificate_profile: Observed<Digest>,
    pub tls_chain_validated: Observed<bool>,
    pub tls_name_validated: Observed<bool>,
    // This is an observation of effective transport encryption, not a configuration flag.
    // SQL Server currently requires the connection DMV; denial is Unavailable.
    pub transport_encrypted: Observed<bool>,
    pub database: Observed<Digest>,
    pub identity: Observed<SessionIdentity>,
    pub isolation: Observed<Isolation>,
    // Applicable only to SQL Server; PostgreSQL must leave it NotRun.
    pub rcsi: Observed<bool>,
    pub local: Observed<LocalDisposition>,
    pub transport: Observed<TransportDisposition>,
    // Canonical v2 observations, independently reconstructed from verified bytes.
    // These digests do not demonstrate certificate trust or remote closure.
    pub tls_protocol_digest: Observed<Digest>,
    pub tls_cipher_digest: Observed<Digest>,
    pub transport_lifetime_digest: Observed<Digest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    UntrustedChain,
    WrongServerName,
    RequiredTlsUnavailable,
    WrongDatabase,
    MandatoryMetadataDenied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    UntrustedChain,
    WrongServerName,
    RequiredTlsUnavailable,
    AcquiredWrongDatabase,
    MandatoryMetadataDenied,
    Unattributed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ControlRecord {
    pub control: Control,
    pub rejection: Observed<Rejection>,
    pub comparable_positive_baseline: Observed<bool>,
    pub no_application_work: Observed<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Issue {
    InvalidManifest,
    Missing,
    NotRun,
    Correlation,
    DuplicateReference,
    OutOfOrder,
    Mismatch,
    SameSession,
    UnexpectedControl,
    Inapplicable,
    ClosureUnconfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Finding {
    pub check: &'static str,
    pub issue: Issue,
}

// Deliberately not a runtime PASS. Only CT-G01 may assess authentic,
// independently attributable evidence and Luis may authorize another stage.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReviewReadiness {
    EligibleForIndependentReview,
    Blocked(Vec<Finding>),
}

struct Validator<'a> {
    fixture: &'a Fixture,
    used: Vec<(Digest, u64)>,
    last_sequence: u64,
    findings: Vec<Finding>,
}

fn nonzero(digest: Digest) -> bool {
    digest.0.iter().any(|&byte| byte != 0)
}

impl<'a> Validator<'a> {
    fn finding(&mut self, check: &'static str, issue: Issue) {
        self.findings.push(Finding { check, issue });
    }

    fn observe<T: Copy>(&mut self, check: &'static str, item: Observed<T>) -> Option<T> {
        match item {
            Observed::Unavailable => { self.finding(check, Issue::Missing); None }
            Observed::NotRun => { self.finding(check, Issue::NotRun); None }
            Observed::Recorded { value, evidence } => {
                if evidence.run != self.fixture.run || evidence.engine != self.fixture.engine
                    || !nonzero(evidence.file) || evidence.sequence == 0 {
                    self.finding(check, Issue::Correlation);
                    return None;
                }
                let key = (evidence.file, evidence.sequence);
                if self.used.contains(&key) {
                    self.finding(check, Issue::DuplicateReference);
                    return None;
                }
                // Sequences are globally increasing in the canonical evidence order,
                // including across files. They are not database timestamps.
                if evidence.sequence <= self.last_sequence {
                    self.finding(check, Issue::OutOfOrder);
                    return None;
                }
                self.last_sequence = evidence.sequence;
                self.used.push(key);
                Some(value)
            }
        }
    }

    fn expect<T: Copy + PartialEq>(
        &mut self, check: &'static str, item: Observed<T>, expected: T,
    ) {
        if let Some(value) = self.observe(check, item) {
            if value != expected { self.finding(check, Issue::Mismatch); }
        }
    }

    fn session(&mut self, session: &Session, role: Digest) -> Option<SessionIdentity> {
        let fixture = *self.fixture;
        self.expect("ordinary-role", session.role, role);
        self.expect("ordinary-permissions", session.ordinary_permissions, true);
        self.expect("fixture-binding", session.fixture_binding, fixture.instance);
        self.expect("version", session.server_version, fixture.version);
        self.expect("tls-destination", session.tls_destination, fixture.tls_destination);
        self.expect("certificate-profile", session.certificate_profile, fixture.certificate_profile);
        self.expect("tls-chain", session.tls_chain_validated, true);
        self.expect("tls-name", session.tls_name_validated, true);
        self.expect("effective-encryption", session.transport_encrypted, true);
        self.expect("database", session.database, fixture.database);
        let identity = self.observe("session-identity", session.identity);
        if let Some(value) = identity {
            if value.process_id == 0 || !nonzero(value.lifetime) {
                self.finding("session-identity", Issue::Mismatch);
            }
        }
        self.expect("isolation", session.isolation, Isolation::ReadCommitted);
        match fixture.engine {
            Engine::SqlServer => self.expect("rcsi", session.rcsi, true),
            Engine::PostgreSql => {
                if !matches!(session.rcsi, Observed::NotRun) {
                    self.finding("rcsi", Issue::Inapplicable);
                }
            }
        }
        if let Some(value) = self.observe("local-release", session.local) {
            if value != LocalDisposition::Released {
                self.finding("local-release", Issue::ClosureUnconfirmed);
            }
        }
        if let Some(value) = self.observe("transport-close", session.transport) {
            if value != TransportDisposition::ClosedObserved {
                self.finding("transport-close", Issue::ClosureUnconfirmed);
            }
        }
        identity
    }

    fn control(&mut self, record: &ControlRecord, expected: Control) {
        if record.control != expected { self.finding("control", Issue::UnexpectedControl); }
        let rejection = match expected {
            Control::UntrustedChain => Rejection::UntrustedChain,
            Control::WrongServerName => Rejection::WrongServerName,
            Control::RequiredTlsUnavailable => Rejection::RequiredTlsUnavailable,
            Control::WrongDatabase => Rejection::AcquiredWrongDatabase,
            Control::MandatoryMetadataDenied => Rejection::MandatoryMetadataDenied,
        };
        self.expect("control-baseline", record.comparable_positive_baseline, true);
        self.expect("control-rejection", record.rejection, rejection);
        self.expect("control-no-application-work", record.no_application_work, true);
    }
}

pub(crate) fn assess(
    fixture: &Fixture,
    dedicated: &Session,
    observer: &Session,
    controls: &[ControlRecord; 5],
) -> ReviewReadiness {
    let mut v = Validator {
        fixture, used: Vec::new(), last_sequence: 0, findings: Vec::new(),
    };
    if ![fixture.run, fixture.image, fixture.instance, fixture.lockfile, fixture.protocol,
          fixture.version, fixture.tls_destination,
          fixture.certificate_profile, fixture.database, fixture.setup_role,
          fixture.dedicated_role, fixture.observer_role].into_iter().all(nonzero)
        || !fixture.candidate_sha.iter().any(|&byte| byte != 0)
        || fixture.setup_role == fixture.dedicated_role
        || fixture.setup_role == fixture.observer_role
        || fixture.dedicated_role == fixture.observer_role {
        v.finding("fixture-manifest", Issue::InvalidManifest);
    }
    let first = v.session(dedicated, fixture.dedicated_role);
    let second = v.session(observer, fixture.observer_role);
    if let (Some(a), Some(b)) = (first, second) {
        if a.process_id == b.process_id { v.finding("session-separation", Issue::SameSession); }
    }
    for (record, expected) in controls.iter().zip([
        Control::UntrustedChain, Control::WrongServerName, Control::RequiredTlsUnavailable,
        Control::WrongDatabase, Control::MandatoryMetadataDenied,
    ]) {
        v.control(record, expected);
    }
    if v.findings.is_empty() {
        ReviewReadiness::EligibleForIndependentReview
    } else {
        ReviewReadiness::Blocked(v.findings)
    }
}
