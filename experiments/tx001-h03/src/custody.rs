//! Offline F01-C: consistency of an externally pinned custody declaration.
//! A digest, declared custodian or locator is not a signature, an authenticated
//! channel, a timestamp, or evidence of independent custody. No runtime authority.
use super::*;

const MAX_RECEIPT: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CustodyExpectation {
    // All four inputs must be retained outside the capture writer's authority.
    // This API cannot determine whether the caller actually did so.
    pub fixture: Fixture,
    pub custodian: Digest,
    pub record: Digest,
    pub receipt_digest: Digest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CustodyDeclaration {
    pub custodian: Digest,
    pub record: Digest,
    pub journal_tip: Digest,
    pub archive_manifest: Digest,
    pub archive_data: Digest,
}

fn nonzero(d: Digest) -> bool { d.0 != [0;32] }

fn fixture_digest(f: &Fixture) -> io::Result<Digest> {
    // Domain separated, canonical representation binds every fixture field.
    // The zero data digest and length here are fixed framing placeholders,
    // not a claim about a real archive or a replacement for its actual digest.
    if f.candidate_sha == [0;20] || ![
        f.run,f.image,f.instance,f.lockfile,f.protocol,f.version,
        f.tls_destination,f.certificate_profile,f.database,f.setup_role,
        f.dedicated_role,f.observer_role
    ].into_iter().all(nonzero) { return Err(invalid()); }
    sha256(format!("h03-custody-fixture-v1\n{}",manifest_bytes(f,Digest([0;32]),0)).as_bytes())
}

// Canonical interchange bytes for an independently supplied declaration.
// No functions here generate a custody claim by reading a capture directory,
// write a receipt alongside the evidence, or establish a trusted anchor.
pub(crate) fn declaration_bytes(f: &Fixture, d: CustodyDeclaration) -> io::Result<String> {
    if ![d.custodian,d.record,d.journal_tip,d.archive_manifest,d.archive_data]
        .into_iter().all(nonzero) { return Err(invalid()); }
    Ok(format!("h03-custody-v1\nrun={}\nengine={}\ncandidate={}\nlock={}\nprotocol={}\nfixture={}\ncustodian={}\nrecord={}\njournal-tip={}\narchive-manifest={}\narchive-data={}\n",
        hex(&f.run.0),engine(f.engine),hex(&f.candidate_sha),hex(&f.lockfile.0),
        hex(&f.protocol.0),hex(&fixture_digest(f)?.0),hex(&d.custodian.0),
        hex(&d.record.0),hex(&d.journal_tip.0),hex(&d.archive_manifest.0),hex(&d.archive_data.0)))
}

fn read_digest(line: Option<&str>, key: &str) -> io::Result<Digest> {
    let value = line.and_then(|s|s.strip_prefix(key)).ok_or_else(invalid)?;
    let digest = parse_digest(value)?;
    if !nonzero(digest) { return Err(invalid()); }
    Ok(digest)
}

// Verify the exact supplied receipt bytes first; canonical re-encoding binds
// the entire fixture (including run, candidate, lock and protocol), declared
// custodian/record and all expected evidence digests. A freshly computed
// receipt digest is not a suitable substitute for an independent anchor.
pub(crate) fn verify_declaration(bytes: &[u8], expected: &CustodyExpectation) -> io::Result<CustodyDeclaration> {
    if bytes.len() > MAX_RECEIPT || !nonzero(expected.receipt_digest)
        || !nonzero(expected.custodian) || !nonzero(expected.record)
        || sha256(bytes)? != expected.receipt_digest { return Err(invalid()); }
    let text = std::str::from_utf8(bytes).map_err(|_|invalid())?;
    let mut lines = text.lines().skip(7);
    let d = CustodyDeclaration {
        custodian:read_digest(lines.next(),"custodian=")?,
        record:read_digest(lines.next(),"record=")?,
        journal_tip:read_digest(lines.next(),"journal-tip=")?,
        archive_manifest:read_digest(lines.next(),"archive-manifest=")?,
        archive_data:read_digest(lines.next(),"archive-data=")?,
    };
    if lines.next().is_some() || d.custodian != expected.custodian || d.record != expected.record
        || declaration_bytes(&expected.fixture,d)?.as_bytes() != bytes { return Err(invalid()); }
    Ok(d)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CustodyConsistency {
    ConsistentDeclaration,
    BlockedJournal,
    MismatchedTerminal { first_sequence: usize },
    MismatchedArchiveData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndependentAuthority {
    // Authenticity, custody, timely completion and authorization are not
    // established by this offline API, even with a correctly pinned receipt.
    NotEstablished,
}

#[derive(Debug)]
pub(crate) struct CustodyReport {
    pub receipt_digest: Digest,
    pub declaration: CustodyDeclaration,
    pub consistency: CustodyConsistency,
    pub correlation: journal::CorrelationReport,
    pub independent_authority: IndependentAuthority,
}

// No capture-derived fallback is allowed for missing or inconsistent expected
// digests. The manifest and journal are checked against the verified receipt;
// compare archive data digest as a redundant bound value from those same
// verified bytes. Preserve the causal report, including capture/fixture
// blocks; a consistent declaration never changes review eligibility.
pub(crate) fn verify_final_custody(receipt: &[u8], expected: &CustodyExpectation,
    journal_directory: &Path, archive_directory: &Path) -> io::Result<CustodyReport> {
    let d = verify_declaration(receipt,expected)?;
    let correlation = journal::correlate_final_archive(journal_directory,archive_directory,
        &expected.fixture,d.journal_tip,d.archive_manifest)?;
    let consistency = if correlation.archive_digest != d.archive_data {
        CustodyConsistency::MismatchedArchiveData
    } else {
        match correlation.state {
            journal::CorrelationState::Matched => CustodyConsistency::ConsistentDeclaration,
            journal::CorrelationState::BlockedJournal => CustodyConsistency::BlockedJournal,
            journal::CorrelationState::Mismatch { first_sequence } =>
                CustodyConsistency::MismatchedTerminal { first_sequence },
        }
    };
    Ok(CustodyReport { receipt_digest:expected.receipt_digest, declaration:d,
        consistency, correlation, independent_authority:IndependentAuthority::NotEstablished })
}
