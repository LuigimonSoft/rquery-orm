# H03-CAP-F01 — offline evidence persistence v1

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
