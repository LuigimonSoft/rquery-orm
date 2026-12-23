//! F01-D: mandatory offline acceptance assessment, not runtime authorization.
//! This boundary never accepts a caller-constructed diagnostic report, raw
//! Terminal, boolean proof, or worker disposition as authorization. It reads
//! separately pinned inputs and verified storage; independent operational
//! proofs cannot be manufactured by this module.
use super::*;
use custody::{CustodyConsistency,CustodyExpectation};
use journal::{CorrelationState,EventKind,EventSource,FixtureConsistency,JournalState,JournalReview,
    SemanticAssessment,SemanticState,TypedJournal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocker {
    MissingExpectation,
    MissingDeclaration,
    InvalidDeclaration,
    CustodyCorrelationUnavailable,
    JournalReadUnavailable,
    ArchiveReadUnavailable,
    Custody(CustodyConsistency),
    Correlation(CorrelationState),
    JournalReadDisagreement,
    Journal(JournalReview),
    JournalStructure,
    JournalSemantics,
    JournalIncomplete,
    JournalTipUnverified,
    FixtureDiscrepant,
    FixtureIncomplete,
    CaptureFailed,
    RecordedFailure(Role,Failure),
    FailureObservationUnavailable(Role),
    DistinctSessionsUnproven,
    ArchiveEvidenceBlocked,
    NegativeControlsUnverified,
    IndependentCustodyUnverified,
    ExperimentalAuthenticityUnverified,
    TimelyWorkerCompletionUnverified,
    ExternalAuthorizationUnavailable,
}

// There is deliberately no Eligible / Pass variant, even if the input
// dossier is internally consistent. A later, independently reviewed runtime
// policy must be a separate decision and cannot derive authority from this API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AcceptanceDisposition { Blocked }

// The reference for a journal field is local to that event file; it is not
// interchangeable with an archive reference. Matching a manifest does not
// resolve a contradictory redundant data digest. All these are diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureSource {
    Journal { event: EventSource, expected_tip_matched: bool },
    Archive { manifest_digest: Digest, data_digest: Digest, declared_data_matched: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FailureDiagnostic {
    pub role: Role,
    pub cause: Failure,
    pub reference: EvidenceRef,
    pub source: FailureSource,
}

#[derive(Debug)]
pub(crate) struct OfflineAssessment {
    // These fields are not caller-supplied decisions.
    blockers: Vec<Blocker>,
    typed_journal: Option<TypedJournal>,
    custody_report: Option<custody::CustodyReport>,
    archive_diagnostic: Option<ReconstructedArchive>,
    archive: Option<ReviewReadiness>,
    failure_diagnostics: Vec<FailureDiagnostic>,
}

impl OfflineAssessment {
    fn new() -> Self {
        // These are operational preconditions that cannot be proved from the
        // current offline formats. In particular, a terminal recorded after
        // a timeout is indistinguishable from an on-time terminal in storage.
        Self { blockers: vec![Blocker::NegativeControlsUnverified,
            Blocker::IndependentCustodyUnverified,Blocker::ExperimentalAuthenticityUnverified,
            Blocker::TimelyWorkerCompletionUnverified,Blocker::ExternalAuthorizationUnavailable],
            typed_journal:None,custody_report:None,archive_diagnostic:None,archive:None,
            failure_diagnostics:Vec::new() }
    }
    pub(crate) fn disposition(&self) -> AcceptanceDisposition { AcceptanceDisposition::Blocked }
    pub(crate) fn blockers(&self) -> &[Blocker] { &self.blockers }
    // Preserve the original correlation assessment; a subsequent typed
    // recovery is separately available, including its own prefix boundary.
    pub(crate) fn journal(&self) -> Option<&SemanticAssessment> {
        self.custody_report.as_ref().map(|c| &c.correlation.journal)
            .or_else(|| self.typed_journal.as_ref().map(|j| &j.report))
    }
    pub(crate) fn custody(&self) -> Option<CustodyConsistency> {
        self.custody_report.as_ref().map(|c| c.consistency)
    }
    pub(crate) fn custody_report(&self) -> Option<&custody::CustodyReport> { self.custody_report.as_ref() }
    pub(crate) fn typed_journal(&self) -> Option<&TypedJournal> { self.typed_journal.as_ref() }
    // This can contain a manifest-verified archive with a contradictory
    // declared data digest; archive() remains absent in that case.
    pub(crate) fn archive_diagnostic(&self) -> Option<&ReconstructedArchive> { self.archive_diagnostic.as_ref() }
    pub(crate) fn archive(&self) -> Option<&ReviewReadiness> { self.archive.as_ref() }
    pub(crate) fn failure_diagnostics(&self) -> &[FailureDiagnostic] { &self.failure_diagnostics }

    fn block(&mut self, b: Blocker) {
        if !self.blockers.contains(&b) { self.blockers.push(b); }
    }

    fn record_journal(&mut self, j: &SemanticAssessment) {
        self.block(Blocker::Journal(j.review));
        if j.structural == JournalState::Corrupt { self.block(Blocker::JournalStructure); }
        if matches!(j.semantic,SemanticState::Invalid | SemanticState::Unavailable) {
            self.block(Blocker::JournalSemantics);
        }
        if j.structural != JournalState::Terminal || j.semantic != SemanticState::Complete {
            self.block(Blocker::JournalIncomplete);
        }
        if !j.expected_tip_matched { self.block(Blocker::JournalTipUnverified); }
        match j.fixture_consistency {
            FixtureConsistency::Discrepant => self.block(Blocker::FixtureDiscrepant),
            FixtureConsistency::Unobserved | FixtureConsistency::Partial => self.block(Blocker::FixtureIncomplete),
            FixtureConsistency::Consistent => {}
        }
        if j.capture_failed { self.block(Blocker::CaptureFailed); }
    }

    fn record_failure(&mut self, role: Role, observed: Observed<Option<Failure>>, source: FailureSource) {
        match observed {
            Observed::Recorded { value:Some(cause),evidence:reference } => {
                self.block(Blocker::RecordedFailure(role,cause));
                self.failure_diagnostics.push(FailureDiagnostic { role,cause,reference,source });
            }
            // none-recorded is not a positive assertion about the outcome.
            Observed::Recorded { value:None,.. } => {}
            Observed::Unavailable | Observed::NotRun => self.block(Blocker::FailureObservationUnavailable(role)),
        }
    }

    fn record_custody(&mut self, c: custody::CustodyReport) {
        if c.consistency != CustodyConsistency::ConsistentDeclaration {
            self.block(Blocker::Custody(c.consistency));
        }
        // The summary can prioritize a data digest discrepancy; retain the
        // independent correlation state and exact first differing row too.
        if c.correlation.state != CorrelationState::Matched {
            self.block(Blocker::Correlation(c.correlation.state));
        }
        self.record_journal(&c.correlation.journal);
        self.custody_report = Some(c);
    }

    fn record_typed_journal(&mut self, j: TypedJournal) {
        if self.custody_report.as_ref().is_some_and(|c| {
            c.correlation.journal != j.report || c.correlation.journal_tip != j.tip
        }) {
            self.block(Blocker::JournalReadDisagreement);
        }
        // Only the causally accepted prefix returned by recover_typed is
        // diagnostic. Even if the expected tip is unmatched, preserve
        // actual observations with that status explicit.
        self.record_journal(&j.report);
        for event in &j.events {
            let source = FailureSource::Journal { event:event.source,expected_tip_matched:j.report.expected_tip_matched };
            match event.kind {
                EventKind::Snapshot { role,observation,.. } => self.record_failure(role,observation.failure,source),
                EventKind::Terminal { dedicated,observer,.. } => {
                    self.record_failure(Role::Dedicated,dedicated.failure,source);
                    self.record_failure(Role::Observer,observer.failure,source);
                }
                EventKind::Start | EventKind::Phase { .. } => {}
            }
        }
        self.typed_journal = Some(j);
    }

    fn record_archive(&mut self, f: &Fixture, a: ReconstructedArchive, declared_data: Digest) {
        let declared_data_matched = a.data_digest == declared_data;
        let source = FailureSource::Archive { manifest_digest:a.manifest_digest,
            data_digest:a.data_digest,declared_data_matched };
        for (role,session) in [(Role::Dedicated,a.dedicated),(Role::Observer,a.observer)] {
            self.record_failure(role,session.failure,source);
        }
        self.archive_diagnostic = Some(a);
        if !declared_data_matched {
            self.block(Blocker::Custody(CustodyConsistency::MismatchedArchiveData));
            return;
        }
        if !matches!(a.distinct_ids,Observed::Recorded { value:true,.. }) {
            self.blockers.push(Blocker::DistinctSessionsUnproven);
        }
        // The archive cannot provide the independent negative control runs.
        // Do not accept a caller's 'synthetic PASS' or fabricated references.
        let controls = [Control::UntrustedChain,Control::WrongServerName,
            Control::RequiredTlsUnavailable,Control::WrongDatabase,Control::MandatoryMetadataDenied]
            .map(|control| ControlRecord { control,rejection:Observed::NotRun,
                comparable_positive_baseline:Observed::NotRun,no_application_work:Observed::NotRun });
        let review = evidence::assess(f,&a.dedicated.session,&a.observer.session,&controls);
        if matches!(&review,ReviewReadiness::Blocked(_)) { self.blockers.push(Blocker::ArchiveEvidenceBlocked); }
        self.archive = Some(review);
    }
}

// Sole F01-D offline decision boundary. Inputs are raw receipt bytes and a
// separately established expectation, not previously computed assertions.
// Failed verification does not imply an absent failure or allow a fallback
// to unpinned data; recovery is diagnostic only and retains its own blockers.
// Both re-reads are anchored to the same expected hashes; no unverified
// bytes from a subsequent read can establish eligibility.
pub(crate) fn assess_final(receipt: Option<&[u8]>, expected: Option<&CustodyExpectation>,
    journal_directory: &Path, archive_directory: &Path) -> OfflineAssessment {
    let mut report = OfflineAssessment::new();
    if receipt.is_none() { report.blockers.push(Blocker::MissingDeclaration); }
    if expected.is_none() { report.blockers.push(Blocker::MissingExpectation); }
    let (Some(receipt),Some(expected)) = (receipt,expected) else { return report; };
    let declaration = match custody::verify_declaration(receipt,expected) {
        Ok(d) => d,
        Err(_) => { report.blockers.push(Blocker::InvalidDeclaration); return report; }
    };
    match custody::verify_final_custody(receipt,expected,journal_directory,archive_directory) {
        Ok(c) => report.record_custody(c),
        Err(_) => report.block(Blocker::CustodyCorrelationUnavailable),
    }
    // Independently recover typed diagnostics against the same pinned tip,
    // regardless of whether the archive or correlation was available.
    match journal::recover_typed(journal_directory,&expected.fixture,Some(declaration.journal_tip)) {
        Ok(j) => report.record_typed_journal(j),
        Err(_) => report.block(Blocker::JournalReadUnavailable),
    }
    match reconstruct_archive(archive_directory,&expected.fixture,declaration.archive_manifest) {
        Ok(a) => report.record_archive(&expected.fixture,a,declaration.archive_data),
        Err(_) => report.block(Blocker::ArchiveReadUnavailable),
    }
    report
}
