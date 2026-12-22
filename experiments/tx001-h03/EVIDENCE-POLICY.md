# H03 offline evidence policy — candidate 1

This change implements the typed, deterministic evidence-policy portion only, in
`src/evidence.rs`. The manifest separates image and instance identity, candidate commit, lockfile and protocol digests. The binary still exits before acquiring a connection.
No evidence in this candidate is presented as observed. No services, database
connections, queries, tests, H04 or integration are authorized or performed.

## Review mapping

- F01: effective encryption is mandatory for both engines, and SQL Server RCSI
  must be on. Denied/unavailable observations block review eligibility. No
  alternative SQL Server DMV evidence route or permission change is introduced.
- F02: chain, name and effective encryption are distinct evidence fields.
  The policy rejects missing/false values and unattributed negative-control
  rejections; wrong logical database requires an acquired connection rejection.
- F03: pure evidence assessment uses no drivers, network, SQL or ORM calls.
  The existing execution-disabled entry point is unchanged.
- F04: expected distinct fixture-instance/version/destination/cert/database bindings and ordinary
  roles are compared, setup is distinct from the two ordinary roles, and
  identical session IDs are rejected. Lifetime evidence is mandatory.
- P3: per-observation references carry engine/run/file digest and strictly
  increasing canonical sequence. Missing, duplicate, invalid, unordered or
  cross-engine references block review eligibility. Local release and transport
  close remain independent. Deadlines are specified constants, not yet enforced.

Digest values refer to sanitized and independently reviewed canonical values.
This layer does not hash files, authenticate provenance, observe transport,
verify privileges, acquire sessions, collect evidence or enforce deadlines.
It validates shape and consistency only. Canonical sequence is logical order
in the dossier, not proof of actual event timing. Both sessions must be
reviewed for overlap and distinctness from actual independently collected
evidence. Checks do not imply that boolean assertions are authentic.

`EligibleForIndependentReview` is neither H03 PASS nor an authorization.
Runtime acquisition, authentic evidence collection and digest verification,
deadline enforcement, permission feasibility and independent review remain
pending. R01 fifth piece and all inherited functional reservations retain their
prior disposition. V3 and gate are unchanged.
