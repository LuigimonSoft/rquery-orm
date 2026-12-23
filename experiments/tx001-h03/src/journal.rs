//! Incremental, redacted H03 journal. No connection or runtime authority.
//! A complete record is synchronized before the next await. A missing terminal
//! record is interrupted evidence, not success. A hash chain is not attestation:
//! detecting deleted suffixes or a rewritten chain requires an externally held tip.
use super::*;
use crate::capture::Metadata;
use std::future::Future;

const MAX_EVENTS: usize = 32;

#[derive(Clone, Copy)]
pub(crate) enum Stage { Acquire, Acquired, Observe, Transport, Close }
impl Stage {
    fn label(self) -> &'static str {
        match self { Self::Acquire => "acquire", Self::Acquired => "acquired",
            Self::Observe => "observe", Self::Transport => "transport", Self::Close => "close" }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum JournalState { Interrupted, Terminal, Corrupt }

pub(crate) struct Recovered {
    pub state: JournalState,
    pub records: Vec<String>,
    pub tip: Digest,
}

pub(crate) struct Journal {
    directory: PathBuf,
    fixture: Fixture,
    binding: Digest,
    sequence: usize,
    tip: Digest,
    unusable: bool,
}

fn binding(f: &Fixture) -> io::Result<Digest> {
    if f.run.0 == [0;32] || f.candidate_sha == [0;20] { return Err(invalid()); }
    sha256(manifest_bytes(f, Digest([0;32]), 0).as_bytes())
}
fn name(sequence: usize) -> String { format!("event-{sequence:06}.v1") }
fn header(binding: Digest, sequence: usize, prev: Digest) -> String {
    format!("h03-journal-v1\nfixture={}\nsequence={}\nprevious={}\n",
        hex(&binding.0), sequence, hex(&prev.0))
}
fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)] { File::open(path)?.sync_all()?; }
    Ok(())
}

impl Journal {
    pub(crate) fn create(directory: &Path, fixture: &Fixture) -> io::Result<Self> {
        let binding = binding(fixture)?;
        let mut builder = DirBuilder::new();
        #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; builder.mode(0o700); }
        builder.create(directory)?;
        sync_directory(directory.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        let mut j = Self { directory: directory.to_owned(), fixture: *fixture, binding,
            sequence: 0, tip: Digest([0;32]), unusable: false };
        j.append("start\n")?;
        Ok(j)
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
                self.note(journal.phase(capture.role, Stage::Close));
            }
            capture.finish(close(owner).await);
            if self.primary.is_none() { self.primary = observed_cause(capture); }
            if self.persistence.is_none() { self.note(journal.snapshot(capture)); }
        }
    }

    pub(crate) fn finish(mut self, journal: &mut Journal, first: Capture, second: Capture)
        -> Result<PairCapture, CoordinationError> {
        let pair = PairCapture::new(first, second);
        if self.primary.is_none() {
            self.primary = observed_cause(&pair.dedicated).or_else(|| observed_cause(&pair.observer));
        }
        if self.persistence.is_none() { self.note(journal.terminal(&pair)); }
        match self.persistence {
            Some(persistence) => Err(CoordinationError {
                primary: self.primary.unwrap_or(PrimaryCause::Persistence), persistence,
                dedicated: Outcome::from(&pair.dedicated), observer: Outcome::from(&pair.observer),
            }),
            None => Ok(pair),
        }
    }
}

const KEYS: [&str;18] = ["failure", "ordinary-role", "ordinary-permissions", "fixture-binding",
    "version", "tls-destination", "certificate-profile", "tls-chain", "tls-name",
    "effective-encryption", "database", "session-identity", "isolation", "rcsi",
    "local-release", "transport-close", "tls-protocol-digest", "tls-cipher-digest"];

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
// or corrupted. Terminal means only the capture returned normally, never PASS.
// Supply a privately retained tip when one exists to detect suffix deletion.
pub(crate) fn recover(directory: &Path, fixture: &Fixture, expected_tip: Option<Digest>) -> io::Result<Recovered> {
    let binding = binding(fixture)?;
    let mut result = Recovered { state: JournalState::Interrupted, records: Vec::new(), tip: Digest([0;32]) };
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
        let record = (|| -> io::Result<(Digest, String)> {
            if result.state == JournalState::Terminal || file.as_os_str() != std::ffi::OsStr::new(&name(sequence)) { return Err(invalid()); }
            let bytes = read_bounded(&directory.join(file))?;
            let text = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
            let (checksum, body) = text.split_once('\n').ok_or_else(invalid)?;
            let digest = parse_digest(checksum.strip_prefix("sha256=").ok_or_else(invalid)?)?;
            if sha256(body.as_bytes())? != digest { return Err(invalid()); }
            let h = header(binding, sequence, result.tip);
            let payload = body.strip_prefix(&h).ok_or_else(invalid)?;
            if !valid_payload(payload, sequence, fixture.engine) { return Err(invalid()); }
            Ok((digest, payload.to_owned()))
        })();
        match record {
            Ok((digest, payload)) => {
                if payload.starts_with("terminal\n") { result.state = JournalState::Terminal; }
                result.records.push(payload);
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
