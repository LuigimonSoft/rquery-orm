//! F01-D: mandatory offline acceptance assessment, not runtime authorization.
//! This boundary never accepts a caller-constructed diagnostic report, raw
//! Terminal, boolean proof, or worker disposition as authorization. It reads
//! separately pinned inputs and verified storage; independent operational
//! proofs cannot be manufactured by this module.
use super::*;
use custody::{CustodyConsistency,CustodyExpectation};
use journal::{FixtureConsistency,JournalState,JournalReview,SemanticAssessment,SemanticState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocker {
    MissingExpectation,
    MissingDeclaration,
    InvalidDeclaration,
    CustodyCorrelationUnavailable,
    JournalReadUnavailable,
    ArchiveReadUnavailable,
    Custody(CustodyConsistency),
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

#[derive(Debug)]
pub(crate) struct OfflineAssessment {
    // These fields are not caller-supplied decisions.
    blockers: Vec<Blocker>,
    journal: Option<SemanticAssessment>,
    custody: Option<CustodyConsistency>,
    archive: Option<ReviewReadiness>,
}

impl OfflineAssessment {
    fn new() -> Self {
        // These are operational preconditions that cannot be proved from the
        // current offline formats. In particular, a terminal recorded after
        // a timeout is indistinguishable from an on-time terminal in storage.
        Self { blockers: vec![Blocker::NegativeControlsUnverified,
            Blocker::IndependentCustodyUnverified,Blocker::ExperimentalAuthenticityUnverified,
            Blocker::TimelyWorkerCompletionUnverified,Blocker::ExternalAuthorizationUnavailable],
            journal:None,custody:None,archive:None }
    }
    pub(crate) fn disposition(&self) -> AcceptanceDisposition { AcceptanceDisposition::Blocked }
    pub(crate) fn blockers(&self) -> &[Blocker] { &self.blockers }
    pub(crate) fn journal(&self) -> Option<&SemanticAssessment> { self.journal.as_ref() }
    pub(crate) fn custody(&self) -> Option<CustodyConsistency> { self.custody }
    pub(crate) fn archive(&self) -> Option<&ReviewReadiness> { self.archive.as_ref() }

    fn record_journal(&mut self, j: SemanticAssessment) {
        self.blockers.push(Blocker::Journal(j.review));
        if j.structural == JournalState::Corrupt { self.blockers.push(Blocker::JournalStructure); }
        if matches!(j.semantic,SemanticState::Invalid | SemanticState::Unavailable) {
            self.blockers.push(Blocker::JournalSemantics);
        }
        if j.structural != JournalState::Terminal || j.semantic != SemanticState::Complete {
            self.blockers.push(Blocker::JournalIncomplete);
        }
        if !j.expected_tip_matched { self.blockers.push(Blocker::JournalTipUnverified); }
        match j.fixture_consistency {
            FixtureConsistency::Discrepant => self.blockers.push(Blocker::FixtureDiscrepant),
            FixtureConsistency::Unobserved | FixtureConsistency::Partial => self.blockers.push(Blocker::FixtureIncomplete),
            FixtureConsistency::Consistent => {}
        }
        if j.capture_failed { self.blockers.push(Blocker::CaptureFailed); }
        self.journal = Some(j);
    }

    fn record_archive(&mut self, f: &Fixture, a: ReconstructedArchive) {
        // Retain failure observations independently: none-recorded means
        // only that no failure was recorded, not that the capture succeeded.
        for (role,session) in [(Role::Dedicated,a.dedicated),(Role::Observer,a.observer)] {
            match session.failure {
                Observed::Recorded { value:Some(cause),.. } => self.blockers.push(Blocker::RecordedFailure(role,cause)),
                Observed::Recorded { value:None,.. } => {}
                Observed::Unavailable | Observed::NotRun => self.blockers.push(Blocker::FailureObservationUnavailable(role)),
            }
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
        Ok(c) => {
            report.custody = Some(c.consistency);
            if c.consistency != CustodyConsistency::ConsistentDeclaration {
                report.blockers.push(Blocker::Custody(c.consistency));
            }
            report.record_journal(c.correlation.journal);
        }
        Err(_) => {
            report.blockers.push(Blocker::CustodyCorrelationUnavailable);
            // Even if the archive is missing or invalid, recover the journal
            // prefix against the verified declaration, without promoting it.
            match journal::recover_typed(journal_directory,&expected.fixture,Some(declaration.journal_tip)) {
                Ok(j) => report.record_journal(j.report),
                Err(_) => report.blockers.push(Blocker::JournalReadUnavailable),
            }
        }
    }
    match reconstruct_archive(archive_directory,&expected.fixture,declaration.archive_manifest) {
        Ok(a) if a.data_digest == declaration.archive_data => report.record_archive(&expected.fixture,a),
        Ok(_) => {
            let mismatch = Blocker::Custody(CustodyConsistency::MismatchedArchiveData);
            if !report.blockers.contains(&mismatch) { report.blockers.push(mismatch); }
        }
        Err(_) => report.blockers.push(Blocker::ArchiveReadUnavailable),
    }
    report
}
