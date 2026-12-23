//! Independent typed view of the causally accepted portion of a v2 journal.
//! Diagnostic only: neither an externally provided tip nor a matching final
//! archive proves origin, timely settlement, or authority to execute.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventSource {
    pub run: Digest,
    pub engine: Engine,
    pub event_sequence: usize,
    pub chain_digest: Digest,
    pub file_digest: Digest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventKind {
    Start,
    Phase { role: Role, stage: Stage },
    Snapshot { role: Role, provisional: bool, observation: ReconstructedSession },
    Terminal { dedicated: ReconstructedSession, observer: ReconstructedSession, distinct_ids: Observed<bool> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TypedEvent {
    pub source: EventSource,
    pub kind: EventKind,
}

// Field EvidenceRef sequences are local to one event file. EventSource
// carries the event's chain sequence. These are not globally ordered archive
// references and must not be passed to the archive eligibility validator.
#[derive(Debug)]
pub(crate) struct TypedJournal {
    pub fixture: Fixture,
    pub tip: Digest,
    pub report: SemanticAssessment,
    pub structural_events: usize,
    pub events: Vec<TypedEvent>,
}

fn parse_role(s: &str) -> io::Result<Role> {
    match s { "dedicated" => Ok(Role::Dedicated), "observer" => Ok(Role::Observer), _ => Err(invalid()) }
}
fn parse_stage(s: &str) -> io::Result<Stage> {
    match s {
        "acquire" => Ok(Stage::Acquire), "acquired" => Ok(Stage::Acquired),
        "observe" => Ok(Stage::Observe), "transport" => Ok(Stage::Transport),
        "close" => Ok(Stage::Close), _ => Err(invalid()),
    }
}

fn source_for(recovered: &Recovered, index: usize) -> io::Result<EventSource> {
    let (chain_digest, file_digest) = *recovered.event_hashes.get(index).ok_or_else(invalid)?;
    Ok(EventSource { run: recovered.fixture.run, engine: recovered.fixture.engine,
        event_sequence: index+1, chain_digest, file_digest })
}

// Uses only the exact recovered payload and recorded full-file digest. The
// caller must have passed structural and causal validation for this index.
fn decode_event(recovered: &Recovered, index: usize) -> io::Result<TypedEvent> {
    let source = source_for(recovered, index)?;
    let payload = recovered.records.get(index).ok_or_else(invalid)?;
    let (head, body) = payload.split_once('\n').ok_or_else(invalid)?;
    let reader = ArchiveReader { records: body.lines().collect(), fixture: &recovered.fixture,
        digest: source.file_digest };
    let kind = if head == "start" { EventKind::Start }
        else if head == "terminal" {
            EventKind::Terminal {
                dedicated: reader.session(0,"dedicated")?,
                observer: reader.session(KEYS.len(),"observer")?,
                distinct_ids: reader.read(2*KEYS.len(),"pair","distinct-ids",decode_bool)?,
            }
        } else {
            let mut fields = head.split('\t');
            let kind = fields.next().ok_or_else(invalid)?;
            let role = parse_role(fields.next().ok_or_else(invalid)?)?;
            match kind {
                "phase" => EventKind::Phase { role, stage: parse_stage(fields.next().ok_or_else(invalid)?)? },
                "snapshot" | "basic-provisional" => EventKind::Snapshot {
                    role, provisional: kind == "basic-provisional", observation: reader.session(0, super::role(role))?,
                },
                _ => return Err(invalid()),
            }
        };
    Ok(TypedEvent { source, kind })
}

// Fresh disk recovery plus mandatory causal assessment before typed decoding.
// Preserve the accepted prefix even on later structural or semantic failure;
// the report and structural count make the boundary explicit. No pass state.
pub(crate) fn recover_typed(directory: &Path, fixture: &Fixture,
    expected_tip: Option<Digest>) -> io::Result<TypedJournal> {
    let recovered = recover(directory, fixture, expected_tip)?;
    let report = recovered.assess();
    let events = (0..report.valid_events).map(|index| decode_event(&recovered,index))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(TypedJournal { fixture: *fixture, tip: recovered.tip,
        structural_events: recovered.records.len(), events, report })
}

// Resolve a field reference to a specific event and canonical row from a new
// verification, with a required expected tip. A structurally invalid suffix
// or causal invalidity blocks reference acceptance here; recover_typed still
// allows diagnostic inspection of the preceding accepted prefix.
pub(crate) fn verify_journal_reference(directory: &Path, fixture: &Fixture,
    expected_tip: Digest, source: EventSource, reference: EvidenceRef, role: &str,
    field: &str, value: &str) -> io::Result<()> {
    let recovered = recover(directory, fixture, Some(expected_tip))?;
    let report = recovered.assess();
    let index = source.event_sequence.checked_sub(1).ok_or_else(invalid)?;
    if !report.expected_tip_matched || matches!(report.semantic, SemanticState::Invalid | SemanticState::Unavailable)
        || index >= report.valid_events || source_for(&recovered,index)? != source
        || reference.run != fixture.run || reference.engine != fixture.engine
        || reference.file != source.file_digest || reference.sequence == 0
        || !valid_value(field,value) || matches!(value,"unavailable" | "not-run") {
        return Err(invalid());
    }
    let (_,body) = recovered.records[index].split_once('\n').ok_or_else(invalid)?;
    let row = usize::try_from(reference.sequence-1).map_err(|_| invalid())?;
    if body.lines().nth(row) != Some(format!("{}\t{}\t{}\t{}",reference.sequence,role,field,value).as_str()) {
        return Err(invalid());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CorrelationState {
    // Only correspondence of two verified canonical representations.
    Matched,
    Mismatch { first_sequence: usize },
    BlockedJournal,
}
#[derive(Debug)]
pub(crate) struct CorrelationReport {
    pub state: CorrelationState,
    pub journal: SemanticAssessment,
    pub journal_tip: Digest,
    pub archive_digest: Digest,
    pub manifest_digest: Digest,
}

// Independent expected digests are required as inputs; their custody is not
// asserted. Compare all 39 canonical terminal rows to the verified archive
// buffer from the same fixture. Even Matched cannot override capture or
// fixture failures, establish timely completion, or grant H03 eligibility.
pub(crate) fn correlate_final_archive(journal_directory: &Path, archive_directory: &Path,
    fixture: &Fixture, expected_tip: Digest, expected_manifest: Digest) -> io::Result<CorrelationReport> {
    let recovered = recover(journal_directory,fixture,Some(expected_tip))?;
    let report = recovered.assess();
    let (archive_digest, data) = read_verified_archive(archive_directory,fixture,expected_manifest)?;
    let text = std::str::from_utf8(&data).map_err(|_| invalid())?;
    let state = if recovered.state != JournalState::Terminal || report.semantic != SemanticState::Complete
        || !report.expected_tip_matched {
        CorrelationState::BlockedJournal
    } else {
        let terminal = recovered.records.last().and_then(|s| s.strip_prefix("terminal\n")).ok_or_else(invalid)?;
        let archive = text.lines().skip(3);
        // The two verifiers require exactly 2*KEYS.len()+1 canonical rows.
        match terminal.lines().zip(archive).position(|(a,b)| a != b) {
            Some(index) => CorrelationState::Mismatch { first_sequence:index+1 },
            None => CorrelationState::Matched,
        }
    };
    Ok(CorrelationReport { state, journal: report, journal_tip: recovered.tip,
        archive_digest, manifest_digest: expected_manifest })
}
