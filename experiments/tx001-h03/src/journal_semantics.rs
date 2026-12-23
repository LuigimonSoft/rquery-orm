//! Offline causal adjudication of a structurally verified journal prefix.
//! No engine, credentials, runtime authority, or self-attestation.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SemanticState { Incomplete, Complete, Invalid, Unavailable }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JournalReview {
    BlockedStructure, BlockedSemantics, BlockedInterrupted,
    BlockedCapture, BlockedFixtureMismatch, BlockedFixtureIncomplete, BlockedIndependentEvidence,
}
// Correspondence with the bound declaration is independent of capture validity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixtureField { Database, Role, Version }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FixtureMismatch {
    pub role: Role,
    pub field: FixtureField,
    pub first_event: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixtureConsistency { Unobserved, Partial, Consistent, Discrepant }
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SemanticAssessment {
    pub structural: JournalState,
    pub semantic: SemanticState,
    pub valid_events: usize,
    pub first_invalid_event: Option<usize>,
    pub reason: Option<&'static str>,
    pub expected_tip_matched: bool,
    pub review: JournalReview,
    // Only internal digest correspondence, not external fixture attestation.
    pub fixture_consistency: FixtureConsistency,
    pub fixture_observed_fields: usize,
    pub fixture_mismatches: Vec<FixtureMismatch>,
    pub capture_failed: bool,
}

const FAIL: usize = 0;
const ROLE: usize = 1;
const VERSION: usize = 4;
const ENC: usize = 9;
const DB: usize = 10;
const ID: usize = 11;
const ISO: usize = 12;
const RCSI: usize = 13;
const LOCAL: usize = 14;
const CLOSE: usize = 15;
const TLS: usize = 16;
const CIPHER: usize = 17;
const TRANSPORT_LIFETIME: usize = 18;
const OBSERVED: [usize;5] = [ROLE, VERSION, DB, ID, ISO];
const ABSENT: [usize;10] = [ROLE, VERSION, ENC, DB, ID, ISO, RCSI, LOCAL, CLOSE, TLS];
// CIPHER checked separately to keep all fields explicit.
type Check = Result<(), &'static str>;

#[derive(Clone, Copy)]
struct Snapshot<'a> { values: [&'a str; KEYS.len()] }
impl<'a> Snapshot<'a> {
    fn parse(lines: impl Iterator<Item = &'a str>) -> Option<Self> {
        let data: Vec<_> = lines.map(|line| line.split('\t').nth(3)).collect::<Option<_>>()?;
        Some(Self { values: data.try_into().ok()? })
    }
    fn pid(self) -> Option<u64> { self.values[ID].split_once(':')?.0.parse().ok() }
    fn lifetime(self) -> Option<&'a str> { Some(self.values[ID].split_once(':')?.1) }
    fn no_metadata(self, engine: Engine, skipped: bool) -> bool {
        let missing = if skipped { "not-run" } else { "unavailable" };
        ABSENT.into_iter().all(|i| self.values[i] == if i == RCSI && engine == Engine::PostgreSql {
            "not-run"
        } else { missing }) && self.values[CIPHER] == missing
            && self.values[TRANSPORT_LIFETIME] == if engine == Engine::PostgreSql { "not-run" } else { missing }
    }
    fn has_metadata(self, engine: Engine) -> bool {
        OBSERVED.into_iter().all(|i| !matches!(self.values[i], "unavailable" | "not-run"))
            && self.pid().is_some()
            && (if engine == Engine::PostgreSql { self.values[RCSI] == "not-run"
                && self.values[TRANSPORT_LIFETIME] == "not-run" }
                else { matches!(self.values[RCSI], "true" | "false")
                    && self.values[TLS] == "unavailable" && self.values[CIPHER] == "unavailable"
                    && (if self.values[ENC] == "unavailable" {
                        self.values[TRANSPORT_LIFETIME] == "unavailable"
                    } else { parse_digest(self.values[TRANSPORT_LIFETIME]).is_ok() }) })
            && [ENC,TLS,CIPHER].into_iter().all(|i| self.values[i] != "not-run")
    }
    fn open(self) -> bool { self.values[LOCAL] == "unavailable" && self.values[CLOSE] == "unavailable" }
    fn same_except(self, other: Self, except: &[usize]) -> bool {
        (0..KEYS.len()).all(|i| except.contains(&i) || self.values[i] == other.values[i])
    }
}

#[derive(Clone, Copy)]
enum State<'a> {
    Idle, Acquiring, Acquired, Observing, Basic(Snapshot<'a>), Transport(Snapshot<'a>),
    Observed(Snapshot<'a>), Closing(Snapshot<'a>), Settled(Snapshot<'a>),
    Unacquired(Snapshot<'a>), Skipped(Snapshot<'a>),
}
impl<'a> State<'a> {
    fn final_snapshot(self) -> Option<Snapshot<'a>> {
        match self { Self::Settled(s) | Self::Unacquired(s) | Self::Skipped(s) => Some(s), _ => None }
    }
    fn observer_resolved(self) -> bool {
        matches!(self, Self::Observed(_) | Self::Unacquired(_) | Self::Skipped(_))
    }
}

struct Expected { database: String, roles: [String;2], empty: String }
impl Expected {
    fn new(engine: Engine) -> io::Result<Self> {
        let database = match engine { Engine::PostgreSql => crate::postgres::DATABASE,
            Engine::SqlServer => crate::mssql::DATABASE };
        Ok(Self { database: hex(&sha256(database.as_bytes())?.0),
            roles: [hex(&sha256(Role::Dedicated.login().as_bytes())?.0),
                hex(&sha256(Role::Observer.login().as_bytes())?.0)],
            empty: hex(&sha256(b"")?.0) })
    }
    fn base_failure(&self, role: usize, s: Snapshot<'_>) -> Option<&'static str> {
        if s.values[DB] != self.database { Some("wrong-database") }
        else if s.values[ROLE] != self.roles[role] { Some("wrong-role") }
        else if s.pid() == Some(0) || s.values[VERSION] == self.empty
            || s.lifetime() == Some(self.empty.as_str()) { Some("invalid-metadata") }
        else { None }
    }
    fn observation_failure(&self, engine: Engine, role: usize, s: Snapshot<'_>) -> &'static str {
        if let Some(failure) = self.base_failure(role, s) { return failure; }
        if s.values[ENC] == "unavailable" { return "metadata-unavailable"; }
        if s.values[ENC] != "true" || s.values[ISO] != "read-committed"
            || (engine == Engine::SqlServer && s.values[RCSI] != "true") { "precondition-failed" }
        else { "none-recorded" }
    }
}
struct Machine<'a> { sessions: [State<'a>;2], terminal: bool, failed: bool }
impl<'a> Machine<'a> {
    fn new() -> Self { Self { sessions: [State::Idle;2], terminal: false, failed: false } }

    fn phase(&mut self, role: usize, phase: &str, expected: &Expected) -> Check {
        let state = self.sessions[role];
        let next = match (state, phase) {
            (State::Idle, "acquire") if role == 0 && matches!(self.sessions[1], State::Idle) => State::Acquiring,
            (State::Idle, "acquire") if role == 1 && matches!(self.sessions[0],
                State::Observed(s) if s.values[FAIL] == "none-recorded") => State::Acquiring,
            (State::Acquiring, "acquired") => State::Acquired,
            (State::Acquired, "observe") => State::Observing,
            (State::Basic(s), "transport") if s.values[DB] == expected.database
                && s.values[ROLE] == expected.roles[role] => State::Transport(s),
            (State::Observed(s), "close") if role == 0 && self.sessions[1].observer_resolved() => State::Closing(s),
            (State::Observed(s), "close") if role == 1 && matches!(self.sessions[0], State::Settled(_)) => State::Closing(s),
            _ => return Err("invalid-phase-transition"),
        };
        self.sessions[role] = next;
        Ok(())
    }

    fn snapshot(&mut self, role: usize, kind: &str, s: Snapshot<'a>, engine: Engine,
        expected: &Expected) -> Check {
        let state = self.sessions[role];
        let next = match (state, kind) {
            (State::Acquiring, "snapshot") if matches!(s.values[FAIL], "connect-deadline" | "acquire-unattributed")
                && s.no_metadata(engine, false) => State::Unacquired(s),
            (State::Idle, "snapshot") if role == 1 && s.values[FAIL] == "peer-unavailable"
                && s.no_metadata(engine, true) && matches!(self.sessions[0],
                    State::Unacquired(_) | State::Observed(_))
                && !matches!(self.sessions[0], State::Observed(d) if d.values[FAIL] == "none-recorded")
                => State::Skipped(s),
            (State::Observing, "basic-provisional") if engine == Engine::SqlServer
                && s.open() && s.has_metadata(engine) && s.values[FAIL] == "none-recorded"
                && s.values[ENC] == "unavailable" => State::Basic(s),
            (State::Observing, "snapshot") if s.open() && s.no_metadata(engine, false)
                && matches!(s.values[FAIL], "query-deadline" | "metadata-unavailable" | "invalid-metadata")
                => State::Observed(s),
            (State::Observing, "snapshot") if engine == Engine::PostgreSql && s.open() && s.has_metadata(engine)
                && s.values[FAIL] == expected.observation_failure(engine, role, s)
                && (s.values[ENC] != "true" || ([TLS,CIPHER].into_iter().all(|i|
                    s.values[i] != "unavailable" && s.values[i] != expected.empty)))
                => State::Observed(s),
            (State::Basic(b), "snapshot") if matches!(expected.base_failure(role, b), Some("wrong-database" | "wrong-role"))
                && s.same_except(b, &[FAIL]) && s.values[FAIL] == expected.observation_failure(engine, role, s)
                => State::Observed(s),
            (State::Transport(b), "snapshot") if s.open() && s.has_metadata(engine)
                // PID and stable login_time digest must stay identical. Only the
                // independently acquired connect_time and encryption may extend basic metadata.
                && s.same_except(b, &[FAIL, ENC, TRANSPORT_LIFETIME])
                && (if s.values[ENC] == "unavailable" {
                    s.values[TRANSPORT_LIFETIME] == "unavailable" &&
                    if expected.base_failure(role, s).is_some() {
                        s.values[FAIL] == expected.observation_failure(engine, role, s)
                    } else { matches!(s.values[FAIL], "query-deadline" | "metadata-unavailable" | "invalid-metadata") }
                } else {
                    s.values[TRANSPORT_LIFETIME] != expected.empty &&
                    s.values[FAIL] == expected.observation_failure(engine, role, s)
                }) => State::Observed(s),
            (State::Closing(previous), "snapshot") if s.same_except(previous, &[FAIL, LOCAL, CLOSE])
                && s.values[LOCAL] == "released"
                && (s.values[CLOSE] == "unconfirmed" || (engine == Engine::PostgreSql && s.values[CLOSE] == "closed-observed"))
                && s.values[FAIL] == (if previous.values[FAIL] == "none-recorded" && s.values[CLOSE] == "unconfirmed" {
                    "close-unconfirmed"
                } else { previous.values[FAIL] }) => State::Settled(s),
            _ => return Err("invalid-snapshot-transition-or-values"),
        };
        self.failed |= s.values[FAIL] != "none-recorded";
        self.sessions[role] = next;
        Ok(())
    }

    fn terminal(&mut self, body: &str) -> Check {
        let a = self.sessions[0].final_snapshot().ok_or("terminal-dedicated-incomplete")?;
        let b = self.sessions[1].final_snapshot().ok_or("terminal-observer-incomplete")?;
        let d = Snapshot::parse(body.lines().take(KEYS.len())).ok_or("terminal-dedicated-parse")?;
        let o = Snapshot::parse(body.lines().skip(KEYS.len()).take(KEYS.len())).ok_or("terminal-observer-parse")?;
        let distinct = match (a.pid(), b.pid()) {
            (Some(x), Some(y)) => if x != 0 && y != 0 && x != y { "true" } else { "false" },
            _ => "unavailable",
        };
        if body.lines().nth(2 * KEYS.len()).and_then(|l| l.split('\t').nth(3)) != Some(distinct) {
            return Err("terminal-distinct-ids-mismatch");
        }
        let mut failed = self.failed;
        for (snapshot, terminal) in [(a,d), (b,o)] {
            let failure = if distinct == "false" && snapshot.values[FAIL] == "none-recorded" {
                "precondition-failed"
            } else { snapshot.values[FAIL] };
            if !terminal.same_except(snapshot, &[FAIL]) || terminal.values[FAIL] != failure {
                return Err("terminal-snapshot-mismatch");
            }
            failed |= failure != "none-recorded";
        }
        self.failed = failed;
        self.terminal = true;
        Ok(())
    }
    fn event(&mut self, event: &'a str, seq: usize, engine: Engine, expected: &Expected) -> Check {
        if seq == 1 { return if event == "start\n" { Ok(()) } else { Err("missing-start") }; }
        if self.terminal { return Err("event-after-terminal"); }
        let (head, body) = event.split_once('\n').ok_or("missing-header")?;
        if head == "terminal" { return self.terminal(body); }
        let mut parts = head.split('\t');
        let kind = parts.next().ok_or("missing-kind")?;
        let role = match parts.next() { Some("dedicated") => 0, Some("observer") => 1, _ => return Err("unknown-role") };
        match kind {
            "phase" => self.phase(role, parts.next().ok_or("missing-phase")?, expected),
            "snapshot" | "basic-provisional" => self.snapshot(role, kind,
                Snapshot::parse(body.lines()).ok_or("snapshot-parse")?, engine, expected),
            _ => Err("unknown-event"),
        }
    }
}

// Compare observations only after structural and causal validation. Never
// count unavailable/not-run fields as matches or interpret a digest match as
// proof of origin. Causal invariants ensure later snapshots cannot rewrite
// the accepted metadata; report each role/field discrepancy once.
fn observe_fixture(f: &Fixture, event: &str, seq: usize, seen: &mut [[bool; 3]; 2],
    mismatches: &mut Vec<FixtureMismatch>) {
    let Some((head, body)) = event.split_once('\n') else { return; };
    let (role, slot) = match head {
        "snapshot\tdedicated" | "basic-provisional\tdedicated" => (Role::Dedicated, 0),
        "snapshot\tobserver" | "basic-provisional\tobserver" => (Role::Observer, 1),
        _ => return, // terminal must match the already evaluated snapshots
    };
    let Some(snapshot) = Snapshot::parse(body.lines()) else { return; };
    for (i, (index, field, expected)) in [
        (DB, FixtureField::Database, f.database),
        (ROLE, FixtureField::Role, if slot == 0 { f.dedicated_role } else { f.observer_role }),
        (VERSION, FixtureField::Version, f.version),
    ].into_iter().enumerate() {
        if let Ok(observed) = parse_digest(snapshot.values[index]) {
            seen[slot][i] = true;
            if observed != expected && !mismatches.iter().any(|m| m.role == role && m.field == field) {
                mismatches.push(FixtureMismatch { role, field, first_event: seq });
            }
        }
    }
}

pub(super) fn assess(recovered: &Recovered) -> SemanticAssessment {
    let mut report = SemanticAssessment {
        structural: recovered.state,
        semantic: SemanticState::Incomplete, valid_events: 0, first_invalid_event: None, reason: None,
        expected_tip_matched: recovered.state != JournalState::Corrupt
            && recovered.expected_tip == Some(recovered.tip),
        review: JournalReview::BlockedInterrupted,
        fixture_consistency: FixtureConsistency::Unobserved,
        fixture_observed_fields: 0, fixture_mismatches: Vec::new(), capture_failed: false,
    };
    let mut machine = Machine::new();
    let mut fixture_seen = [[false; 3]; 2];
    match Expected::new(recovered.fixture.engine) {
        Ok(expected) => {
            for (i, event) in recovered.records.iter().enumerate() {
                if let Err(reason) = machine.event(event, i+1, recovered.fixture.engine, &expected) {
                    report.semantic = SemanticState::Invalid;
                    report.first_invalid_event = Some(i+1);
                    report.reason = Some(reason);
                    break;
                }
                report.valid_events += 1;
                observe_fixture(&recovered.fixture, event, i+1, &mut fixture_seen, &mut report.fixture_mismatches);
            }
            if report.semantic != SemanticState::Invalid && machine.terminal { report.semantic = SemanticState::Complete; }
        }
        Err(_) => { report.semantic = SemanticState::Unavailable; report.reason = Some("semantic-hashing-unavailable"); }
    }
    report.capture_failed = machine.failed;
    report.fixture_observed_fields = fixture_seen.iter().flatten().filter(|seen| **seen).count();
    report.fixture_consistency = if !report.fixture_mismatches.is_empty() { FixtureConsistency::Discrepant }
        else if report.fixture_observed_fields == 6 { FixtureConsistency::Consistent }
        else if report.fixture_observed_fields != 0 { FixtureConsistency::Partial }
        else { FixtureConsistency::Unobserved };
    report.review = if recovered.state == JournalState::Corrupt { JournalReview::BlockedStructure }
        else if matches!(report.semantic, SemanticState::Invalid | SemanticState::Unavailable) { JournalReview::BlockedSemantics }
        else if report.fixture_consistency == FixtureConsistency::Discrepant { JournalReview::BlockedFixtureMismatch }
        else if recovered.state != JournalState::Terminal || report.semantic != SemanticState::Complete { JournalReview::BlockedInterrupted }
        else if machine.failed { JournalReview::BlockedCapture }
        else if report.fixture_consistency != FixtureConsistency::Consistent { JournalReview::BlockedFixtureIncomplete }
        else { JournalReview::BlockedIndependentEvidence };
    // Even a complete, consistent, externally matched chain lacks independent
    // proof of transport trust, ordinary permissions, fixture identity, timing,
    // authenticity and negative controls. No self-issued eligibility.
    report
}
