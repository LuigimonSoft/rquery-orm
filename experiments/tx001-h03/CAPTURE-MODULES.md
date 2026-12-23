# H03 capture module candidate — compile only

Base: 2531f59b4e009024e722c68d4b96d0a4ce49b977. This change is confined to
the experimental package. The executable still unconditionally exits with
code 2; no run, services, tests, H04 or production changes.

## Implementation and limits

- Fixed disposable local fixture endpoints (IPv4 loopback only; TLS identity
  localhost), fixed database names `rquery_tx001_h03_pg` and
  `rquery_tx001_h03_ms`, ordinary role labels `h03_dedicated` and
  `h03_observer`. These names are proposed, not provisioned or attested.
  Credentials are arguments, never logged; no network target arguments,
  arbitrary SQL, setup credentials, pool, retry, or alternate TLS route.
- Both drivers request mandatory TLS using default trust/name verification.
  No runtime assertion of verified certificate chain, server identity or
  ordinary privileges is synthesized from these settings.
- PostgreSQL reads own database, role, version, PID, lifetime, isolation,
  effective TLS state, protocol and cipher. A PG client owner retains the
  driver task through close; cancellation aborts rather than detaches it.
  Only successful task completion yields observed transport termination.
- SQL Server reads own session metadata and RCSI separately from the mandatory
  connection DMV. If the DMV is unavailable, partial evidence is retained;
  it cannot be accepted as encrypted. No grants/fallback. Local release and
  transport confirmation are distinct: dropping a Tiberius client alone
  leaves transport Unconfirmed. This blocks a complete evidence assessment.
- Shared absolute budget: 180 seconds per engine, 15 connection, 5 per
  query, 10 close for an awaitable close. Reserve two close intervals before
  new acquisition/metadata work. SQL Server local drop is synchronous.
- Capture coordinates two owned sessions before releasing either and compares their observed IDs. Records remain in-memory only. The shared types use the
  existing evidence engine, isolation and disposition enums; no authentic
  evidence refs, digests, permission proofs or TLS assertions are fabricated.
  The independent evidence validator remains unchanged. Independent proof of simultaneous live sessions, fixture attestation,
  serialization/digest verification, negative control attribution, and
  proof of SQL Server transport close are still pending. No H03 PASS claimed.
- Errors are fixed classifications, not raw driver messages. Generic
  acquisition failure is deliberately unattributed.

## Verification

Existing branch workflow: `cargo check --locked --bin tx001-h03`.
Only the experimental package is checked. The unchanged V3 source/lock,
nested lock equality and false gate are verified by the existing job.

This candidate requires independent static review before any change to the
disabled entry point. B01/F01 retain their previous disposition; B02/F02/F03,
R01, H03/H04 remain open as applicable.
