# TX-001 — Design closure addendum (revision 0.4 candidate)

Status: **design only, pending independent revalidation and owner approval**. Applies to PR #35 at the v0.3 reference `cd539b4102d8608be66a74072bcf68b2f3bf941a`. It supplements [CONTRACT-0.2.md](CONTRACT-0.2.md) and [API-AND-EXECUTION.md](API-AND-EXECUTION.md). Where they differ, this document describes the proposed revised contract; the v0.3 Rust sketch and JSON checker remain historical candidate artifacts, not updated executable specifications. No production code, dependencies, tests, workflows, public API approval, merge, release, or change to #26/#30. Scope remains sequential explicit-key INSERT of one mapped entity type, preserving ordinary repositories and SQLite.

## Evidence and limits

- Baseline CI [#343](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50931946874): 5/5 on the v0.3 SHA; does not exercise TX-001.
- [Native isolated run](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50934490208) used the exact v0.3 source: PostgreSQL 16.16/psycopg 3.3.10, 7/7; SQL Server 2022 16.0.4335.5/pyodbc 5.3.0, 6/6. PostgreSQL loopback used no TLS; SQL Server loopback trusted a self-signed certificate in the disposable control. Neither proves production TLS or Rust ORM behavior. These settings are not a template for the new adapter.
- Standalone signature type-check and scope-escape negative check provide compile-time evidence only. No TX-001 runtime ORM case has been executed (0/23 per motor in the v0.3 oracle).

## TX03-F01 — Connection configuration and identity

The proposed dedicated-session provider accepts typed target and authentication configuration, with a required verified transport policy and an expected logical database identity. The endpoint and expected database are distinct from credentials. Use standard driver/library certificate trust and server-name verification; do not silently downgrade, accept untrusted peers, or infer trust from a successful connection. If the configured driver/profile cannot implement the requested verification, fail before BEGIN with a redacted configuration/acquisition error. Check the connected logical database against the intended one before BEGIN; a mismatch is terminal. Use normal least-privilege test credentials. Existing constructor behavior is not permission to change those constructors or duplicate their transport choices.

Keep connection details, credentials, driver messages, rejected values and callback payloads out of public formatting, tracing and error chains. A diagnostic opt-in, if designed later, must be separate from this increment. Acceptance: use disposable services with provisioned test trust and matching identity, verify successful connection and rejected invalid trust, mismatched identity, unavailable verified transport, or incorrect logical database; require no BEGIN/callback on rejection. Record only fixture labels and sanitized stages, never secret material. Verify using the actual chosen Rust drivers before accepting the adapter, not the native Python control.

## TX03-F02 — Ownership, cancellation and serialization

A private owner holds the dedicated physical connection independently of the caller's future. The callback may run on the caller side under the provisional higher-ranked lifetime; only typed scoped commands and callback completion reach the owner. The caller never owns the native client or gets a public DatabaseRef. The owner remains responsible for settlement/cleanup from BEGIN dispatch through terminal disposition.

Admission and dispatch are distinct. Serialize their decisions with cancellation and the one permitted finalization handoff. Track one active scoped operation at a time. Closing admission prevents any subsequent work from dispatching; dropped or abandoned admitted work must not be treated as a successful insert. If dispatch happened and the result is not consumed, poison the scope and settle/retire it before finalization. Cancel before COMMIT handoff wins over success, including callback unwind and in-flight BEGIN; after handoff, handle outcome rather than trying to undo it. No callback starts before acknowledged BEGIN. A successful callback cannot override a sticky failure, outstanding operation, or cancellation. Normal repositories keep their own sessions. Close rather than reuse the dedicated session in this increment.

Use explicit state evidence with a single ordering for admission, dispatch, acknowledged result, callback completion, cancellation and finalization. Model and review the state transitions before any implementation; test only legitimate fixture operations. No claim of cleanup during process abort or a runtime that cannot schedule the owner. A non-confirmed terminal is not reported as a rollback.

## TX03-F03 — Typed terminal results

The current signature is a sketch; public names, numeric IDs and payload layout remain unapproved. The proposed classifications are:

| Stage | Observable public classification |
| --- | --- |
| Configuration/connection/identity fails | Acquisition failure; callback never started. |
| BEGIN definitely rejected | Begin failure; callback never started; close session. |
| BEGIN dispatched with uncertain completion | Begin outcome/cleanup unconfirmed; no callback, no reuse. |
| Insert validation, eligibility, native rejection or unexpected affected rows | Sticky first sanitized scoped failure; stop admission, roll back. |
| Callback returns application error without earlier scoped failure | Callback failure, roll back. |
| Callback catches earlier scoped failure | Earlier scoped failure remains primary; no COMMIT. |
| Pre-handoff cancellation/unwind | Cancel/unwind outcome, settle and clean up; no COMMIT. |
| COMMIT definitely acknowledged | Success with owned callback result. |
| COMMIT conclusively not committed | Commit rejected; separately record cleanup disposition. |
| COMMIT status cannot be established | Commit outcome unknown; discard session; no automatic retry or compensation. |
| Rollback acknowledged / conclusive | Rolled back with original cause. |
| Rollback uncertain or cleanup deadline reached | Rollback unconfirmed with original cause retained safely. |

The original typed application error can be available to the caller through an explicit typed accessor, not automatically included in Debug, Display, source chains or logs. Avoid source-chain forwarding of sensitive driver errors. Define precedence as first sticky scoped failure, otherwise callback error or cancellation; preserve separate cleanup state. A future mapping into RQuery's documented numeric error scheme requires explicit design approval; no invented or reassigned numeric codes in this addendum.

## TX03-F04 — Observable evidence, not flags

On test-only observation channels, collect ordered events for admission, native dispatch, driver completion, callback start/result, cancel observation, COMMIT/ROLLBACK handoff and acknowledgement. Use monotonic sequence numbers, a per-case identifier and sanitized session labels; do not print SQL parameters or connection strings. Record exact rows from a separately identified, verified observer before and after finalization. A first successful insert must be observed at driver completion to establish causality of a later rollback. In sticky-error tests require no later dispatch, no COMMIT and exact prior rows. Rejected acquisition/BEGIN must show no callback and no work admitted.

PostgreSQL: observe exact baseline rows through an independent READ COMMITTED observer before finalization and exact final rows afterward. SQL Server: predeclare the fixture isolation mode; either verify exact prior rows with row-versioned non-dirty reads or require positive engine evidence of a waiting read followed by its observed result after finalization. A timeout, client-started flag, or absence of returned rows alone is insufficient. Repeat on commit and rollback, using synchronization and bounded deadlines instead of sleeps. Keep the observer separate from setup and ordinary repositories.

## TX03-F05 — Settlement and remote disposition

Distinguish local closure/no reuse from positively established original remote session retirement and database outcome. Capture stable identity of the original live session (engine-specific identity together with a lifetime discriminator where available); numeric session ID alone can be recycled. Observe remote session and, where supported by normal test permissions, transaction/lock cleanup separately. Require not reissuing the old handle and distinct fresh-session recovery plus exact data results. If observation is unavailable or bounded settlement expires, record cleanup unconfirmed rather than claiming remote retirement. Do not increase production privileges.

Plan separate cases for cancellation before acquire/BEGIN, BEGIN in flight, after acknowledged write, INSERT in flight or abandoned, ROLLBACK in flight, callback unwind, and post-COMMIT handoff. At each point report admitted/dispatched/acknowledged events, local disposition and independently observed remote outcome. Lost COMMIT acknowledgement has processed and not-processed fixture variants; mark any adapter-seam evidence as such, without claiming it demonstrates real transport behavior. Both must remain unknown to the consumer. Separate the return classification from eventual observer state; never use an observer timeout as definitive commit/rollback proof.

## Residual P3 checklist

- TX03-R01: before freezing the signature, compile ordinary captures and supported Send call sites; compile-fail scope escape, overlapping mutable operations, detached task transfer, scope cloning and native/raw access. A compile-fail check is API-contract evidence, not functional RED.
- TX03-R02: version a revised report schema with exact commit SHA, run/job or local command, tool/driver/server versions, redacted event/row records and raw output artifact digest; verify against actual source and logs. Separate oracle comparisons, native controls, ORM functional runs, compile checks, and adapter-seam cases. Do not treat self-described provenance as attestation. The v0.3 oracle remains unchanged until authorized separately.
- TX03-R03: use asymmetric composite keys and an ordinary ASCII apostrophe in an exactly read-back parameterized string; add a distinct Unicode value if desired. Check ordered pairs and literal values without normalization.
- TX03-R04: identify disposable control transport separately; no production transport acceptance from either existing control. Secure Rust provider validation is an independent gate.

## Incremental gate after review

1. Revalidate this document against the exact candidate SHA and the independent v0.3 findings. Mark each finding addressed in design or still open; do not mark it functionally closed.
2. Obtain owner acceptance of the candidate contract and separate permission to prepare a compilable test harness or experimental shim, with no public API freeze by implication.
3. First functional pair on **both** engines: TX-COMMIT as positive control (two insert acknowledgements and exact independent committed rows), TX-ROLLBACK-CALLBACK as causal rollback (acknowledged insert, deliberate typed callback failure, confirmed rollback and exact baseline rows). Report actual compile and execution outcome; missing method, fixture failure, or baseline autocommit is not functional RED. When a test already passes, classify coverage rather than manufacture a failure.
4. Extend with native/caught/validation failures, composite keys, nonparticipation and visibility; independently validate cancellation, ambiguous completion, remote retirement and TLS before final acceptance. Use the existing MSSQL E2E and PostgreSQL disposable fixtures as service templates without changing existing workflows in this phase.
5. Only later owner authorization permits minimal implementation, exact-SHA real-engine CI, independent review, and integration. No GREEN or native check alone closes RQ-AC-009.

**Exit status for revision 0.4:** proposal only. No runtime claim, no functional RED/GREEN, no acceptance of RQ-AC-009. Keep PR #35 in draft until the owner authorizes the next gate.
