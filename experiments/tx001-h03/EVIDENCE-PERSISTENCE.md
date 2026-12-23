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
