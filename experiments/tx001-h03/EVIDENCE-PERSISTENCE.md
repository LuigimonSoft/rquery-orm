# H03-CAP-F01 — offline evidence persistence (historical v1 description)

Base: 3eca1b3def0f27d394bf10bf90cdbfc55e940e25. Scope: experimental package only.
Neither driver coordinator, Cargo manifest/lock, V3, nor disabled main behavior changes.

## Interface and record format

`persistence::persist_pair` takes the already returned `PairCapture`, a declared
`Fixture` and a new directory under a trusted private parent. It writes
`capture.v1` (UTF-8/LF, fixed field order) and `manifest.v1` (UTF-8/LF).
No directory reuse. Each record has sequence, role, field and canonical value,
tab separated. Explicit failure, missing/not-run, isolation, effective encryption,
RCSI, identity/lifetime, protocol/cipher digests, local release and transport
disposition are retained. All unobserved claims remain unavailable.
The manifest binds the complete declared fixture, exact candidate/lock/protocol
digests, data file size and SHA-256. It does not hash itself. The returned
manifest digest must be retained separately by the reviewer.

Strings from metadata are hashed as their exact UTF-8 bytes. Identity is
decimal PID/SPID plus colon plus lifetime SHA-256. Booleans and enumerations
are fixed tokens. No credentials, raw driver errors, DSNs, or arbitrary raw
metadata are written. A digest is not anonymization; restrict access to the
dossier, since low-entropy metadata can be guessed.

## Verification and linkage

Files are created without overwriting, synced and reread; Unix file/dir modes
are 0600/0700. The implementation assumes a trusted private directory parent
and trusted Linux runtime, including /usr/bin/sha256sum (fixed absolute path,
stdin, no shell or PATH lookup). No Cargo dependencies change. Failure to
write, hash, sync or verify returns an error and no verified references.
Incomplete directories are retained but are not successful dossiers.
The size cap is 64 KiB per file/input.

`verify_archive` checks expected manifest digest, canonical declared manifest,
data digest, header, record count, field order, sequence and value grammar.
`verify_reference` resolves a particular run/engine/file/sequence and expected
canonical record. `Persisted::sessions` binds only the observed typed values
to EvidenceRef after successful verification. `Persisted::assess` verifies
again before calling the existing offline validator; all negative controls
are NOT_RUN and the TLS trust/name, fixture binding and privilege proofs are
unavailable. It cannot produce H03 PASS. File integrity is not proof of
capture origin or factual correctness; no signature/attestation is implied.

## Remaining limitations

This is the offline persistence boundary for a returned in-memory pair, not an
enabled runtime entry point or a crash-surviving per-operation event journal.
If acquisition is cancelled before returning a pair, this writer cannot
reconstruct it; F04 remains open. An independent reviewer must corroborate
expected fixture and TLS identity, permission evidence, session simultaneity,
external digest custody and eventual runtime evidence. No real capture,
hashing of real metadata, tests or engines are executed as part of this change.
The offline archive checker validates bytes and record grammar, not authenticity.

CI: existing compile-only `cargo check --locked --bin tx001-h03`.

## PERSIST-F01-A — independent archive reconstruction (v2)

The historical v1 description above is not the current format or CI. The
experimental journal and archive now use v2; the current CI is standalone
`cargo check` plus synthetic offline persistence tests. The journal's
incremental recovery and causal assessment remain unchanged.

The v2 archive comprises `capture.v2` and `manifest.v2`, with 19 canonical
fields for each session followed by the distinct-ids observation for the pair.
`reconstruct_archive(directory, expected_fixture, expected_manifest_digest)`
first verifies the exact manifest, the data digest, framing, sequence, field
order and grammar, then reconstructs all typed observations and references
from the same verified byte buffer. No writer, in-memory PairCapture, or
connection is required. The transport-lifetime, TLS protocol and TLS cipher
digests are retained in the typed Session; failure tokens and distinct IDs
are retained separately. A recorded none-recorded failure token does not
assert success. Unavailable and not-run remain distinct.

`Persisted` no longer retains typed sessions. Its session access and offline
assessment both reconstruct verified storage. The writer compares the typed
readback against its transient encoding view before returning. An independent
reader can work after the original writer and pair are destroyed.

This intervention does not supply independent custody or authenticity of the
expected manifest digest, reconstruct typed journal events, authenticate
fixtures/TLS, establish remote session closure, or authorize any runtime
consumer. The existing trusted private directory assumption remains. The
v2 byte format is unchanged and v1 is not silently reinterpreted.


## F01-B — Independent typed journal recovery (offline)

The v2 wire format is unchanged. `recover_typed` first verifies the chain and then always evaluates its causal semantics before decoding the accepted prefix. Structural and semantic rejection remain visible even when earlier observations are recoverable. This is a diagnostic API, not an acceptance API.

Each typed event retains the chain ordinal, chain/body digest and full event-file SHA-256 computed from the same verified bytes. Field references identify the full event file and its local canonical row (not an archive row or a globally ordered event number). Unavailable and not-run fields have no observation reference. `verify_journal_reference` requires a separately supplied expected tip and checks the specific event, field, role and canonical value against a fresh recovery. Do not interchange journal and archive references.

`correlate_final_archive` requires the expected journal tip and expected archive manifest digest. It compares all 39 canonical terminal rows to the verified final archive, only after a structurally terminal, semantically complete journal. Mismatches report the first differing row. A match is internal correspondence only: fixture mismatches and capture failures remain visible in the semantic report. No matching hash or terminal establishes timely worker completion, independent custody, experimental authenticity, or permission to execute. Those guarantees and mandatory acceptance-consumer controls remain pending in F01-C/D. No runtime entry point is enabled.


## F01-C — Custody declaration and provenance consistency (offline)

The existing journal and archive remain v2. The separate bounded canonical
receipt uses `h03-custody-v1`, with LF endings, fixed field order and lowercase
hex. It binds the run, engine, candidate SHA, lockfile and protocol, a
domain-separated digest of all declared fixture fields, opaque custodian and
record identifiers, final journal chain tip, archive manifest digest and
archive data digest. The receipt digest is held separately, not embedded in
the receipt. No credentials, raw server names or sensitive driver payloads
are included. This is a new independent interchange format, not a change to
the capture or journal format.

The independent review procedure is deliberately external to the capture
writer:

1. Before runtime is ever authorized, Luis and the independent reviewer must
   establish the expected fixture, source revision, lockfile, protocol,
   intended custodian and record identity from independently verified sources.
2. A future custodian must receive the original finalized artifact and digests
   through an authenticated channel, record the exact receipt bytes in
   separately controlled storage and retain its SHA-256 independently of the
   capture writer. Preserve acquisition/transfer records and trusted source
   references (candidate, CI/run/job, fixture provisioning, artifact digest).
   Do not derive the expected receipt digest from the untrusted copy being
   verified. Do not replace an absent pin with a newly computed one.
3. A separate reviewer supplies the expected fixture, custodian, record and
   pinned receipt digest along with the receipt bytes to the offline verifier.
   The verifier checks exact canonical framing and all declarations, verifies
   the journal and archive against the receipt's expected digests, compares
   the final canonical observations and checks the redundant archive data
   digest against the same verified archive bytes.
4. Missing, inconsistent or unverifiable inputs must block acceptance. Keep
   diagnostic reports and independent custody evidence; do not edit or
   regenerate an original receipt to resolve a discrepancy. A new receipt
   requires independent custody and an independently retained new pin.

`verify_final_custody` produces a consistency report (including the unchanged
journal assessment) or an error. ConsistentDeclaration means only that the
supplied declaration and evidence correspond. It can coexist with capture
failure or fixture discrepancy. The report has an explicit independent
authority state of NotEstablished, even for a self-consistent declaration.
A caller could supply a locally constructed receipt and a matching hash; the
API cannot prove that its inputs were independently obtained, that the
custodian exists, that a source revision was actually executed, or that a
worker completed before a deadline. No signature, trusted timestamp,
authenticated transfer or live custody storage is implemented here. Those
operational proofs and their review are required separately before any
runtime acceptance. F01-D must enforce mandatory acceptance-consumer
controls rather than relying on this diagnostic consistency result.
All newly exercised receipts and provenance identifiers are synthetic.


## F01-D — Mandatory offline acceptance assessment (no execution authority)

The new `acceptance::assess_final` boundary takes receipt bytes, a separately
retained custody expectation, and journal/archive directories. It cannot
take a caller-constructed correlation/semantic/custody report, a boolean
proof of TLS or permissions, an asserted worker disposition, or an offline
PASS as evidence. Missing or invalid receipt/expectation blocks evaluation
without a fallback to unpinned bytes.

After verifying the declaration it uses F01-C custody verification, which
includes F01-B chain verification, causal assessment, fixture consistency,
and exact terminal/39-record archive correlation. It reconstructs the
archive against the same pinned manifest and redundant data digest and invokes
the existing evidence policy with all independent negative-control evidence
explicitly NotRun. The second archive read is independently checked against
those same digests; a failed read cannot substitute unverified observations.
The report retains the journal assessment (including invalid-event boundary
and fixture discrepancies), custody consistency, archive findings, recorded
per-session causes and missing pair separation. If correlation fails due to
an unavailable archive or journal, it attempts pinned journal diagnosis
separately and retains both blocks rather than inventing a successful capture.

The private report fields are derived only from this assessment. Its only
decision variant is Blocked. A complete terminal and consistent receipt,
including after a late blocking-worker completion, cannot establish timely
settlement, independent custody, actual experimental provenance, negative
control execution, or permission from Luis. These are explicit unconditional
blockers in this offline revision. No caller-provided timing flag can remove
them: a future independently controlled mechanism must record and corroborate
the absolute deadline, worker start and joined result, dispatch and settlement
identity and the same run/fixture/evidence digests. A timed-out worker that
later finishes must not retroactively qualify as timely completion.

The older recovery, reference and correlation APIs remain diagnostic only.
They must never be used as substitutes for the mandatory acceptance assessment.
There is no runtime consumer in this revision, nor a positive authorization
type; a future real consumer must be independently reviewed to enforce this
boundary and all external proof/authorization requirements. The main entry
point, gate, production code, prior wire formats and dependencies are untouched.
All tests use synthetic storage and (where applicable) synthetic workers only.


### PERSIST-F01-D-P2-01 — Accumulated diagnostic provenance

The offline assessment retains the entire typed causal journal prefix,
including events and their original field references, independently of
whether the final archive is absent, invalid, or consistent. It separately
retains the original custody/correlation report, including both the custody
summary and the correlation state (and first differing canonical row).
A fresh typed recovery is pinned to the same declared journal tip. If the
two reads disagree, the assessment preserves both results and records a
diagnostic disagreement blocker; a later read cannot erase earlier blocks.

Recorded individual causes carry role, cause, original EvidenceRef and
explicit source. Journal sources identify the event ordinal, chain and
full-file digests and whether the expected tip matched. Only the causally
accepted events are used; corruption or an invalid suffix cannot generate
a terminal observation. Archive sources identify the verified manifest
and data digests and whether the redundant declared data digest matched.
A manifest-verified but data-discrepant archive can be examined separately
as a diagnostic, not as archive evidence-policy acceptance. An unverified
archive produces no archive observations or failure references. Values
none-recorded, unavailable and not-run do not fabricate causes.

Summary blockers are accumulated without erasing their individual
diagnostic references. In particular, a custody data-digest discrepancy
cannot suppress an independently determined terminal discrepancy. All
operational blockers and the sole Blocked disposition remain unchanged.
No wire formats, subordinate verification mechanisms or runtime controls
are altered.

## H03-CAP-F04-A: supervised ownership (offline preparation)

The driver entry points return an OwnerSupervisor, which owns the task's
JoinHandle. The task owns the journal and the resources; a polled borrowed
wait can be dropped without dropping or detaching the owner task. It
requests cooperative cancellation, and the supervisor can subsequently
join the same task. Explicit cancellation uses the same signal. No direct
public cancelable capture_pair entry point remains.

Both drivers check the signal at acquisition and observation boundaries.
SQL Server also checks before starting its transport observation. Already
dispatched bounded operations are allowed to return under their original
budget; this is not an atomic cancellation of driver I/O. In particular,
a signal racing an already dispatched operation or terminal write cannot
retroactively prevent that operation. On observing cancellation, the
owner retires the journal and attempts disposal of each acquired resource
using the existing budget, without manufacturing a terminal or treating
cancellation as a persistence error. Cancellation results retain observed
causes and independently report local and transport dispositions. A
cancelled result is not an accepted PairCapture. Earlier verified
checkpoints remain diagnostic evidence; observations during cancellation
need not have been persisted.

Dropping the supervisor itself requests cancellation and aborts the owner
task as a last resort: it is NOT confirmation of settlement. Runtime
shutdown, panic, abrupt process loss, driver-internal acquisition
uncertainty and blocking work that outlives a deadline are not resolved
by this mechanism. A join error is not a successful closure report.
The synthetic tests exercise the supervision and settlement mechanisms,
not live driver behavior. No runtime entry point, gate, or authorization
is enabled; CAP-F04-A remains subject to independent review.

## H03-CAP-F04-B: local operation dispositions (offline preparation)

The supervised result also carries redacted in-memory Progress, separately
from the canonical evidence and existing failure and settlement report.
Each role distinguishes TLS setup (PG), TCP setup (SQL Server), driver
connection, basic observation, transport observation, local release and
transport wait. A first poll is only a local invocation boundary, never
proof that a request reached the remote server. NotReached is not a
positive assertion; cancellation/deadline before first poll, a started
but unconfirmed operation, a timely local return and a late local return
are represented separately. The returned failure token, when available,
is retained independently of the deadline classification. No raw errors
or connection details are recorded.

Acquisition stages share a single cutoff, and cancellation is checked
before the next stage. Once started, an operation is allowed to return
within its existing deadline. If the local driver actually returns a
late owner, retain it and attempt disposal under the original close
budget. Do not run metadata or acquire the peer after that outcome.
The diagnostic result is DeadlineInterrupted (or Cancelled if cancellation
is also observed), not a normal completed pair. The journal is retired
and no terminal is constructed for this path. A timeout before a driver
owner is available does not prove that no remote session exists.

Late observation results do not become timely metadata. PostgreSQL's
transport wait is recorded independently of local release; SQL Server
reports local release without claiming a confirmed transport close.
A terminal attempt records whether it was skipped, returned successfully,
or failed, with the existing blocking-worker disposition. A sample of
the cancellation signal is retained after settlement; Finished does not
prove absence of concurrent or later cancellation. The supervisor can
also report the signal after join. None of these classifications confers
review eligibility or external authenticity.

Progress is diagnostic memory, not a new journal or archive format.
Existing durable checkpoints, causal verification, custody and acceptance
remain unchanged. There is no guarantee of recovery of this memory after
owner panic, abort, process loss, or runtime shutdown. All newly tested
operations are synthetic; no motor or production route is enabled.

## H03-CAP-F04-C: exceptional completion diagnostic v1

After supervised settlement, both coordinators attempt a redacted diagnostic
for an interrupted or failed capture, including a returned pair with
failures or missing/unconfirmed dispositions, or cancellation sampled after
settlement. A completely satisfactory returned pair without sampled
cancellation needs no exceptional record. This does not replace the
existing final archive, journal, custody receipt, or acceptance evaluator.

The sibling directory <journal-name>.exceptional-v1 contains exceptional.v1,
a fixed ordered UTF-8/LF record with explicit field indices and a distinct
domain-separated digest binding all declared fixture fields. It includes
run, engine, candidate, the last owner-acknowledged journal chain tip and
sequence, its worker disposition and retirement state, completion kind,
primary and persistence diagnostics, terminal disposition, cancellation
sample and both roles' redacted progress and local/transport outcomes.
No raw metadata, passwords, or driver error text are written. OS error
kinds are represented by a fixed redacted category (unlisted kinds are
other-unclassified; the original in-memory result remains unchanged).

Creation is exclusive in the same trusted private parent (0700 directory,
0600 file on Unix); the writer synchronizes and rereads bytes. All hashing
and filesystem work is on a blocking worker using only the remaining original
budget after resource settlement. A deadline or failure returns its own
WriteDisposition and never replaces the original cause or capture result.
A timed-out worker can still write later: only Written supplies a digest
returned opportunely to the owner. Never retry into an existing directory
or derive an expected digest from the candidate file when reviewing it.
The original journal is not modified or reopened. A missing budget or
exhausted budget prevents the diagnostic write; no closure is inferred.

The reader requires an independently supplied nonzero SHA-256 of the exact
report and an expected fixture; it verifies strict line count, order, token
grammar and binding before yielding fields from that same verified buffer.
DiagnosticFieldRef is distinct from canonical EvidenceRef and includes run,
engine, report digest and local record ordinal. References resolve only
against independently verified bytes. The anchor comparison checks the
recorded chain digest at the specified position using normal journal
recovery; it distinguishes an exact structural prefix, a later suffix,
a prefix with subsequent corruption, an unverified prefix and unavailable
storage. A valid prefix does not establish semantic completeness, timeliness,
or authenticity. A failed anchor check preserves the report for diagnosis,
not acceptance. A journal worker might have written an unconfirmed suffix
after the last owner-acknowledged checkpoint; the report never asserts
the acknowledged tip is the last physical record.

The cancellation flag is the existing post-settlement sample taken before
the diagnostic worker starts; it cannot prove absence of a signal during
or after the diagnostic write. The supervisor retains the separate live
signal. No promise of recovery is made after panic, loss of supervisor,
process loss or exhaustion of the global budget. The new reader is solely
diagnostic; all existing offline acceptance blockers remain unconditional.
No format of existing canonical evidence, gate, or runtime entry point
is changed.
