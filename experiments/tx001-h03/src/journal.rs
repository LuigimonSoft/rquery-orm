//! Incremental, redacted H03 journal. No connection or runtime authority.
//! A complete record is synchronized before the next await. A missing terminal
//! record is interrupted evidence, not success. A hash chain is not attestation:
//! detecting deleted suffixes or a rewritten chain requires an externally held tip.
use super::*;
use crate::capture::{Budget, Metadata};
use crate::evidence::CLOSE_SECONDS;
use std::future::Future;

#[path = "journal_semantics.rs"]
mod semantics;
pub(crate) use semantics::{SemanticAssessment, SemanticState, JournalReview,
    FixtureConsistency, FixtureField, FixtureMismatch};

#[path = "journal_reconstruction.rs"]
mod reconstruction;
pub(crate) use reconstruction::{recover_typed, verify_journal_reference, correlate_final_archive,
    TypedJournal, TypedEvent, EventSource, EventKind, CorrelationReport, CorrelationState};

const MAX_EVENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage { Acquire, Acquired, Observe, Transport, Close }
impl Stage {
    fn label(self) -> &'static str {
        match self { Self::Acquire => "acquire", Self::Acquired => "acquired",
            Self::Observe => "observe", Self::Transport => "transport", Self::Close => "close" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JournalState { Interrupted, Terminal, Corrupt }

pub(crate) struct Recovered {
    pub state: JournalState,
    pub records: Vec<String>,
    pub tip: Digest,
    fixture: Fixture,
    expected_tip: Option<Digest>,
    // Per accepted structural record: chain/body digest and exact file digest.
    // Kept separately from diagnostic payloads; never supplied by the caller.
    event_hashes: Vec<(Digest, Digest)>,
}
impl Recovered {
    // Structural recovery is preserved independently of semantic rejection.
    // This API cannot grant runtime eligibility or authenticate observations.
    pub(crate) fn assess(&self) -> SemanticAssessment { semantics::assess(self) }
}

#[derive(Clone)]
pub(crate) struct Journal {
    directory: PathBuf,
    fixture: Fixture,
    binding: Digest,
    sequence: usize,
    tip: Digest,
    unusable: bool,
    budget: Option<Budget>,
    work: BlockingDisposition,
}

// A timeout of spawn_blocking is NOT a cancellation of a running syscall
// or SHA-256 child. Unknown work must never be treated as joined or retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockingDisposition { NotStarted, Joined, Unconfirmed }

#[derive(Debug)]
pub(crate) struct TimedCreateError {
    pub kind: io::ErrorKind,
    pub work: BlockingDisposition,
}

pub(crate) async fn wait_worker<T>(deadline: Instant, mut worker: tokio::task::JoinHandle<io::Result<T>>)
    -> (io::Result<T>, BlockingDisposition) {
    match tokio::time::timeout_at(deadline, &mut worker).await {
        Ok(Ok(value)) => {
            let value = if Instant::now() >= deadline { Err(expired()) } else { value };
            (value, BlockingDisposition::Joined)
        }
        Ok(Err(_)) => (Err(invalid()), BlockingDisposition::Unconfirmed),
        Err(_) => {
            // Abort only prevents a queued task from starting. A running
            // blocking task can finish later. The caller retires its journal.
            worker.abort();
            (Err(expired()), BlockingDisposition::Unconfirmed)
        }
    }
}

fn binding(f: &Fixture) -> io::Result<Digest> {
    if f.run.0 == [0;32] || f.candidate_sha == [0;20] { return Err(invalid()); }
    sha256(manifest_bytes(f, Digest([0;32]), 0).as_bytes())
}
fn name(sequence: usize) -> String { format!("event-{sequence:06}.v2") }
fn header(binding: Digest, sequence: usize, prev: Digest) -> String {
    format!("h03-journal-v2\nfixture={}\nsequence={}\nprevious={}\n",
        hex(&binding.0), sequence, hex(&prev.0))
}
pub(super) fn sync_directory(path: &Path) -> io::Result<()> {
    check_worker_deadline()?;
    #[cfg(unix)] {
        let file = File::open(path)?;
        check_worker_deadline()?;
        file.sync_all()?;
    }
    check_worker_deadline()
}

impl Journal {
    pub(crate) fn create(directory: &Path, fixture: &Fixture) -> io::Result<Self> {
        let binding = binding(fixture)?;
        let mut builder = DirBuilder::new();
        #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; builder.mode(0o700); }
        check_worker_deadline()?;
        builder.create(directory)?;
        check_worker_deadline()?;
        sync_directory(directory.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        let mut j = Self { directory: directory.to_owned(), fixture: *fixture, binding,
            sequence: 0, tip: Digest([0;32]), unusable: false, budget: None,
            work: BlockingDisposition::NotStarted };
        j.append("start\n")?;
        Ok(j)
    }

    // The one runtime-eligible constructor starts the absolute budget before
    // hashing the fixture or creating a directory. No resources are acquired
    // if initialization times out. The entry point remains disabled.
    pub(crate) async fn create_timed(directory: PathBuf, fixture: Fixture) -> Result<Self, TimedCreateError> {
        let budget = Budget::new();
        let deadline = budget.journal_deadline(2 * CLOSE_SECONDS);
        if Instant::now() >= deadline {
            return Err(TimedCreateError { kind: io::ErrorKind::TimedOut, work: BlockingDisposition::NotStarted });
        }
        let worker = tokio::task::spawn_blocking(move || with_worker_deadline(deadline, || Self::create(&directory, &fixture)));
        let (out, work) = wait_worker(deadline, worker).await;
        let mut j = out.map_err(|error| TimedCreateError { kind: error.kind(), work })?;
        j.budget = Some(budget);
        j.work = work;
        Ok(j)
    }

    // Retire without inventing a persistence error or changing worker disposition.
    pub(crate) fn retire(&mut self) { self.unusable = true; }

    // Last checkpoint returned to this owner, not necessarily the final
    // on-disk tip: an unconfirmed blocking worker can finish later.
    pub(super) fn diagnostic_anchor(&self) -> super::exceptional::Anchor {
        super::exceptional::Anchor { sequence: self.sequence, tip: self.tip,
            work: self.work, retired: self.unusable }
    }
    pub(super) fn diagnostic_fixture(&self) -> Fixture { self.fixture }
    pub(super) fn diagnostic_path(&self) -> io::Result<PathBuf> {
        let mut name = self.directory.file_name().ok_or_else(invalid)?.to_os_string();
        name.push(".exceptional-v1");
        Ok(self.directory.with_file_name(name))
    }

    pub(crate) fn budget(&self) -> Option<Budget> { self.budget }
    #[cfg(test)]
    pub(crate) fn test_budget(&mut self, budget: Budget) { self.budget = Some(budget); }
    #[cfg(test)]
    pub(crate) fn work_disposition(&self) -> BlockingDisposition { self.work }

    // Synchronous methods remain for already-accredited offline tests only.
    // Runtime coordinators require a timed journal. Clone private state so
    // a timed-out worker cannot update the original or initiate another event.
    async fn timed_event(&mut self, reserve: u64,
        event: impl FnOnce(&mut Self) -> io::Result<()> + Send + 'static) -> io::Result<()> {
        if self.unusable { return Err(invalid()); }
        let Some(budget) = self.budget else { return event(self); };
        let deadline = budget.journal_deadline(reserve);
        if budget.now() >= deadline {
            self.unusable = true;
            self.work = BlockingDisposition::NotStarted;
            return Err(expired());
        }
        let mut copy = self.clone();
        self.unusable = true;
        self.work = BlockingDisposition::Unconfirmed;
        let worker = tokio::task::spawn_blocking(move || {
            with_worker_deadline(deadline, || event(&mut copy))?;
            Ok(copy)
        });
        let (out, work) = wait_worker(deadline, worker).await;
        self.work = work;
        let mut copy = out?;
        copy.work = work;
        *self = copy;
        Ok(())
    }

    pub(crate) async fn phase_timed(&mut self, r: Role, stage: Stage, reserve: u64) -> io::Result<()> {
        self.timed_event(reserve, move |j| j.phase(r, stage)).await
    }

    pub(crate) async fn snapshot_timed(&mut self, capture: &Capture, reserve: u64) -> io::Result<()> {
        let capture = capture.clone();
        self.timed_event(reserve, move |j| j.snapshot(&capture)).await
    }

    pub(crate) async fn basic_timed(&mut self, r: Role, metadata: &Metadata) -> io::Result<()> {
        let metadata = metadata.clone();
        self.timed_event(2 * CLOSE_SECONDS, move |j| j.basic(r, &metadata)).await
    }

    async fn terminal_timed(&mut self, pair: &PairCapture) -> io::Result<()> {
        let pair = pair.clone();
        self.timed_event(0, move |j| j.terminal(&pair)).await
    }

    pub(crate) fn require_new(&self, engine: Engine) -> io::Result<()> {
        if self.fixture.engine != engine || self.sequence != 1 || self.unusable { return Err(invalid()); }
        Ok(())
    }

    fn append(&mut self, payload: &str) -> io::Result<()> {
        if self.unusable { return Err(invalid()); }
        // Poison on any failed write, sync, or readback. Never overwrite or
        // attempt to turn a partial write into a completed event.
        self.unusable = true;
        if self.sequence >= MAX_EVENTS { return Err(invalid()); }
        let sequence = self.sequence + 1;
        let body = header(self.binding, sequence, self.tip) + payload;
        let digest = sha256(body.as_bytes())?;
        let bytes = format!("sha256={}\n{}", hex(&digest.0), body);
        if bytes.len() > MAX_FILE { return Err(invalid()); }
        let path = self.directory.join(name(sequence));
        write_new(&path, bytes.as_bytes())?;
        sync_directory(&self.directory)?;
        if read_bounded(&path)? != bytes.as_bytes() { return Err(invalid()); }
        self.sequence = sequence;
        self.tip = digest;
        self.unusable = false;
        Ok(())
    }

    pub(crate) fn phase(&mut self, r: Role, stage: Stage) -> io::Result<()> {
        self.append(&format!("phase\t{}\t{}\n", role(r), stage.label()))
    }

    // Poison even if canonicalization/hash fails before a file is opened.
    fn encode_append(&mut self, build: impl FnOnce(&Self) -> io::Result<String>) -> io::Result<()> {
        if self.unusable { return Err(invalid()); }
        let payload = match build(self) {
            Ok(payload) => payload,
            Err(error) => { self.unusable = true; return Err(error); }
        };
        self.append(&payload)
    }

    pub(crate) fn snapshot(&mut self, capture: &Capture) -> io::Result<()> {
        self.encode_append(|j| {
            if capture.engine != j.fixture.engine { return Err(invalid()); }
            let mut enc = Encoder { text: format!("snapshot\t{}\n", role(capture.role)), sequence: 0 };
            encode_capture(&mut enc, capture)?;
            Ok(enc.text)
        })
    }

    // Provisional metadata is not a completed transport observation.
    pub(crate) fn basic(&mut self, r: Role, metadata: &Metadata) -> io::Result<()> {
        self.encode_append(|j| {
            if j.fixture.engine != Engine::SqlServer { return Err(invalid()); }
            let c = Capture::acquired(Engine::SqlServer, r);
            let mut enc = Encoder { text: format!("basic-provisional\t{}\n", role(r)), sequence: 0 };
            encode_observation(&mut enc, &c, Some(metadata))?;
            Ok(enc.text)
        })
    }

    fn terminal(&mut self, pair: &PairCapture) -> io::Result<()> {
        self.encode_append(|j| {
            if pair.dedicated.engine != j.fixture.engine || pair.observer.engine != j.fixture.engine
                || pair.dedicated.role != Role::Dedicated || pair.observer.role != Role::Observer {
                return Err(invalid());
            }
            let mut enc = Encoder { text: "terminal\n".into(), sequence: 0 };
            encode_capture(&mut enc, &pair.dedicated)?;
            encode_capture(&mut enc, &pair.observer)?;
            enc.field("pair", "distinct-ids", pair.distinct_ids, false, boolean);
            Ok(enc.text)
        })?;
        self.unusable = true;
        Ok(())
    }

    pub(crate) fn finish(&mut self, pair: PairCapture) -> io::Result<PairCapture> {
        self.terminal(&pair)?;
        Ok(pair)
    }
}

// The return channel is redacted and independent of the failed journal.
// It reports only observed local/transport dispositions, not remote settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrimaryCause { Capture(Role, Failure), Persistence }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub failure: Option<Failure>,
    pub local: Option<LocalDisposition>,
    pub transport: Option<TransportDisposition>,
}
impl From<&Capture> for Outcome {
    fn from(c: &Capture) -> Self {
        Self { failure: c.failure, local: c.local, transport: c.transport }
    }
}

#[derive(Debug)]
pub(crate) struct CoordinationError {
    pub primary: PrimaryCause,
    pub persistence: io::ErrorKind,
    pub persistence_work: BlockingDisposition,
    pub dedicated: Outcome,
    pub observer: Outcome,
}

#[derive(Debug)]
pub(crate) struct CancelledCapture {
    pub primary: Option<PrimaryCause>,
    pub persistence: Option<io::ErrorKind>,
    pub persistence_work: BlockingDisposition,
    pub dedicated: Outcome,
    pub observer: Outcome,
}

pub(crate) struct Settlement {
    primary: Option<PrimaryCause>,
    persistence: Option<io::ErrorKind>,
}

fn observed_cause(c: &Capture) -> Option<PrimaryCause> {
    c.failure.filter(|f| *f != Failure::PeerUnavailable)
        .map(|f| PrimaryCause::Capture(c.role, f))
}

impl Settlement {
    pub(crate) fn new(first: &Capture, second: &Capture, work: io::Result<()>) -> Self {
        let mut s = Self { primary: observed_cause(first).or_else(|| observed_cause(second)), persistence: None };
        s.note(work);
        s
    }

    fn note(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            if self.persistence.is_none() {
                self.persistence = Some(error.kind());
                if self.primary.is_none() { self.primary = Some(PrimaryCause::Persistence); }
            }
        }
    }

    // No journal operations after its first failure; still attempt each
    // owned close. The supplied close uses the original shared budget.
    // Cancellation of this settlement itself remains an unconfirmed case.
    pub(crate) async fn close_owned<T, F, Fut>(&mut self, journal: &mut Journal,
        owner: Option<T>, capture: &mut Capture, close: F)
    where F: FnOnce(T) -> Fut, Fut: Future<Output = TransportDisposition> {
        if let Some(owner) = owner {
            if self.persistence.is_none() {
                let reserve = if capture.role == Role::Dedicated { 2 * CLOSE_SECONDS } else { CLOSE_SECONDS };
                self.note(journal.phase_timed(capture.role, Stage::Close, reserve).await);
            }
            capture.finish(close(owner).await);
            if self.primary.is_none() { self.primary = observed_cause(capture); }
            if self.persistence.is_none() {
                let reserve = if capture.role == Role::Dedicated { CLOSE_SECONDS } else { 0 };
                self.note(journal.snapshot_timed(capture, reserve).await);
            }
        }
    }

    // On cooperative cancellation the journal is retired. Still dispose
    // each owned resource under its original budget, without a fake terminal.
    pub(crate) async fn close_cancelled_owned<T, F, Fut>(&mut self,
        owner: Option<T>, capture: &mut Capture, close: F)
    where F: FnOnce(T) -> Fut, Fut: Future<Output = TransportDisposition> {
        if let Some(owner) = owner {
            capture.finish(close(owner).await);
            if self.primary.is_none() { self.primary = observed_cause(capture); }
        }
    }

    pub(crate) fn cancelled(self, journal: &Journal, first: &Capture, second: &Capture) -> CancelledCapture {
        CancelledCapture { primary: self.primary, persistence: self.persistence,
            persistence_work: journal.work, dedicated: Outcome::from(first), observer: Outcome::from(second) }
    }

    fn complete(&self, pair: PairCapture, journal: &Journal) -> Result<PairCapture, CoordinationError> {
        match self.persistence {
            Some(persistence) => Err(CoordinationError {
                primary: self.primary.unwrap_or(PrimaryCause::Persistence), persistence,
                persistence_work: journal.work,
                dedicated: Outcome::from(&pair.dedicated), observer: Outcome::from(&pair.observer),
            }),
            None => Ok(pair),
        }
    }

    fn prepare_pair(&mut self, first: Capture, second: Capture) -> PairCapture {
        let pair = PairCapture::new(first, second);
        if self.primary.is_none() {
            self.primary = observed_cause(&pair.dedicated).or_else(|| observed_cause(&pair.observer));
        }
        pair
    }

    // Offline synchronous compatibility, only used by existing tests.
    pub(crate) fn finish(mut self, journal: &mut Journal, first: Capture, second: Capture)
        -> Result<PairCapture, CoordinationError> {
        let pair = self.prepare_pair(first, second);
        if self.persistence.is_none() { self.note(journal.terminal(&pair)); }
        self.complete(pair, journal)
    }

    pub(crate) async fn finish_timed(self, journal: &mut Journal, first: Capture, second: Capture)
        -> Result<PairCapture, CoordinationError> {
        let mut status = super::operations::TerminalAttempt::NotAttempted;
        self.finish_traced(journal, first, second, &mut status).await
    }

    pub(crate) async fn finish_traced(mut self, journal: &mut Journal, first: Capture, second: Capture,
        status: &mut super::operations::TerminalAttempt) -> Result<PairCapture, CoordinationError> {
        use super::operations::TerminalAttempt;
        let pair = self.prepare_pair(first, second);
        if self.persistence.is_none() {
            let result = journal.terminal_timed(&pair).await;
            *status = match &result {
                Ok(()) => TerminalAttempt::ReturnedOk,
                Err(error) => TerminalAttempt::Failed { kind: error.kind(), work: journal.work },
            };
            self.note(result);
        }
        self.complete(pair, journal)
    }
}


fn valid_payload(payload: &str, sequence: usize, engine: Engine) -> bool {
    if !payload.ends_with('\n') || payload.contains('\r') { return false; }
    let Some((first, rest)) = payload.split_once('\n') else { return false; };
    if sequence == 1 { return payload == "start\n"; }
    let mut parts = first.split('\t');
    let kind = parts.next().unwrap_or("");
    let mut expected = Vec::new();
    match kind {
        "phase" => return rest.is_empty()
            && matches!(parts.next(), Some("dedicated" | "observer"))
            && matches!(parts.next(), Some("acquire" | "acquired" | "observe" | "transport" | "close"))
            && parts.next().is_none(),
        "basic-provisional" | "snapshot" => {
            if kind == "basic-provisional" && engine != Engine::SqlServer { return false; }
            let Some(r @ ("dedicated" | "observer")) = parts.next() else { return false; };
            if parts.next().is_some() { return false; }
            expected.extend(KEYS.iter().map(|key| (r, *key)));
        }
        "terminal" if parts.next().is_none() => {
            for r in ["dedicated", "observer"] { expected.extend(KEYS.iter().map(|key| (r, *key))); }
            expected.push(("pair", "distinct-ids"));
        }
        _ => return false,
    }
    rest.lines().count() == expected.len() && rest.lines().zip(expected).enumerate().all(
        |(i, (line, (r, key)))| {
            let fields: Vec<_> = line.split('\t').collect();
            fields.len() == 4 && fields[0] == (i+1).to_string() && fields[1] == r
                && fields[2] == key && valid_value(key, fields[3])
        })
}

// Recover the verified prefix even when a later record is truncated, missing
// or corrupted. Terminal is structural ONLY: a timed-out blocking worker
// may have written it late. Require a timely joined result and externally
// held tip before treating it as a completed capture, never as H03 PASS.
// Supply a privately retained tip when one exists to detect suffix deletion.
pub(crate) fn recover(directory: &Path, fixture: &Fixture, expected_tip: Option<Digest>) -> io::Result<Recovered> {
    let binding = binding(fixture)?;
    let mut result = Recovered { state: JournalState::Interrupted, records: Vec::new(), tip: Digest([0;32]), fixture: *fixture, expected_tip, event_hashes: Vec::new() };
    let mut names = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if names.len() >= MAX_EVENTS || !entry.file_type()?.is_file() {
            result.state = JournalState::Corrupt;
            return Ok(result);
        }
        names.push(entry.file_name());
    }
    names.sort();
    for (i, file) in names.iter().enumerate() {
        let sequence = i+1;
        let record = (|| -> io::Result<(Digest, Digest, String)> {
            if result.state == JournalState::Terminal || file.as_os_str() != std::ffi::OsStr::new(&name(sequence)) { return Err(invalid()); }
            let bytes = read_bounded(&directory.join(file))?;
            let text = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
            let (checksum, body) = text.split_once('\n').ok_or_else(invalid)?;
            let digest = parse_digest(checksum.strip_prefix("sha256=").ok_or_else(invalid)?)?;
            if sha256(body.as_bytes())? != digest { return Err(invalid()); }
            let h = header(binding, sequence, result.tip);
            let payload = body.strip_prefix(&h).ok_or_else(invalid)?;
            if !valid_payload(payload, sequence, fixture.engine) { return Err(invalid()); }
            // EvidenceRef.file refers to the exact complete event file, not
            // the distinct chain digest computed over the body alone.
            let file_digest = sha256(&bytes)?;
            Ok((digest, file_digest, payload.to_owned()))
        })();
        match record {
            Ok((digest, file_digest, payload)) => {
                if payload.starts_with("terminal\n") { result.state = JournalState::Terminal; }
                result.records.push(payload);
                result.event_hashes.push((digest, file_digest));
                result.tip = digest;
            }
            Err(_) => { result.state = JournalState::Corrupt; return Ok(result); }
        }
    }
    if result.records.is_empty() || expected_tip.is_some_and(|tip| tip != result.tip) {
        result.state = JournalState::Corrupt;
    }
    Ok(result)
}

// The diagnostic anchor refers only to the last checkpoint acknowledged
// by the owner. Do not treat a matching prefix as a terminal or a custody proof.
pub(super) fn inspect_diagnostic_anchor(directory: &Path, fixture: &Fixture,
    anchor: &super::exceptional::Anchor) -> super::exceptional::AnchorMatch {
    use super::exceptional::AnchorMatch;
    match recover(directory, fixture, None) {
        Err(_) => AnchorMatch::Unavailable,
        Ok(r) => {
            if anchor.sequence == 0 || r.event_hashes.get(anchor.sequence - 1)
                .map(|(chain, _)| *chain) != Some(anchor.tip) {
                return AnchorMatch::NotVerified;
            }
            if r.state == JournalState::Corrupt { AnchorMatch::PrefixWithCorruption }
            else if r.records.len() > anchor.sequence { AnchorMatch::PrefixWithSuffix }
            else { AnchorMatch::ExactStructuralPrefix }
        }
    }
}
