# TX-001: proposed contract and acceptance gates (revision 0.2)

This addendum supersedes the open design choices in [revision 0.1](DESIGN-AND-TESTPLAN.md). It addresses TX-F01–TX-F09 for independent revalidation. No Rust implementation, execution, public API approval, or closure of RQ-AC-009. SQLite and migrations remain unchanged.

## Session ownership and scope (F01, F02)

- Initial implementation candidate: a fresh, exclusively owned physical session per transaction, obtained from the chosen server adapter through a dedicated provider. No pool or lease in v0.2. The provider must target the same configured logical database using normal TLS/authentication; validate it in the disposable fixture. No new credentials, privileges, or connection-string logging.
- The dedicated session is not published as a `DatabaseRef`; do not introduce a breaking change to constructors, enum variants, ordinary repositories, or the SQLite API. The public Rust signature still needs review. The transaction owns the session through finalization and closes it on **every** terminal outcome; there is no same-session reuse in this increment. Detaching or cloning the scoped repository is disallowed. Scoped inserts run sequentially through exclusive mutable access; the callback cannot own the client or issue arbitrary SQL.
- Ordinary repositories keep using their original sessions. The ORM does not queue them behind the dedicated session or enroll them in its transaction. Native lock contention is still possible and is not a violation of this rule. The non-participation test uses a separate table so that a contested row, range lock, or lock escalation cannot masquerade as ORM serialization.

## Insert contract and sticky failure (F03, F04)

Use the existing explicit-key INSERT mapping and parameter binding, preserving component association and order. Accept eligible simple and composite explicit keys; no generated or absent key. Reuse the existing validation and sanitized error convention for ordinary inserts; never embed rejected values or native error text in public formatting. Require one inserted row. The callback receives only the scoped repository, not native protocol controls.

**Any failed scoped insert marks the scope failed**, including a pre-dispatch validation error, native rejection, or unexpected row count. Remember the first sanitized failure. Reject subsequent inserts in a failed scope without dispatch and never send COMMIT, even when the callback catches the error and returns success. A callback error without any insert failure also requests rollback. If both exist, the first scoped failure is primary; a distinct callback error may be retained only if safe to expose. If rollback also fails, keep the primary cause and return a separate sanitized cleanup classification. Do not change ordinary INSERT or `validate()` behavior.

## Completion, cancellation and errors (F05, F06)

| Stage | Terminal rule |
|---|---|
| Before acquisition / BEGIN dispatch | No transaction to clean up; callback has not run. |
| BEGIN in flight | Session is quarantined. Await completion before cleanup when possible; otherwise close. Never start callback without confirmed BEGIN. |
| Callback or INSERT in flight | On cancellation or unwind before COMMIT handoff, stop admission, settle in-flight work if possible, attempt rollback, and close. If cleanup cannot run or be confirmed, retire the session and do not claim confirmed rollback. Propagate unwind after initiating cleanup; process abort is outside the guarantee. |
| Before COMMIT handoff | Dispatch only once, after a successful callback, an unfailed scope and all inserts settled. Make cancellation versus handoff a single explicit transition. |
| After COMMIT handoff | Acknowledged commit is success. Return a definite non-commit only on conclusive engine evidence. Lost or ambiguous reply is `CommitOutcomeUnknown`; retire session and do not retry, send a compensating update, or imply rollback. Caller cancellation cannot undo handoff. |
| Rollback | Report rollback only on acknowledgement or conclusive observation. Failed or unknown cleanup is distinct from the original insert/callback failure. Close the physical session in all outcomes. |

The library, rather than the caller's future, owns the physical session once server work is dispatched. Use a cleanup owner that survives caller cancellation; on runtime shutdown with no viable cleanup task, close transport and retain no reusable handle. The proposed error names are placeholders. Report acquisition/BEGIN, insert/callback, rollback cleanup and unknown commit separately. Logical “clean” is not proof of physical connection reuse.

## Acceptance cases (F07–F09)

Run the cases against real PostgreSQL and SQL Server with unique disposable databases, the existing E2E setup as a template, and an independently connected row observer. Check database identity before any setup; never point the fixtures at a shared default database. Record server and exact driver versions, dependency lock, workflow/job or command, exit status, candidate SHA, and full redacted row assertions. Use explicit synchronization and bounded deadlines, not sleeps.

| Case | Evidence required |
|---|---|
| TX-COMMIT and TX-ROLLBACK-NATIVE | Apply the existing oracle. First write succeeds through the ORM; the duplicate is classified at the second insert; expected rows are exact. Add a simple/composite key binding control with asymmetric key parts and a quoted string read back exactly. |
| TX-ROLLBACK-CALLBACK | Successful scoped insert of a fresh key, then return a unique application error from the callback. No rejected SQL is issued. Require propagation of that error, confirmed rollback, and exact prior rows from the external observer. |
| TX-CAUGHT-NATIVE / TX-CAUGHT-VALIDATION | Callback catches the second insert error and returns success; further scoped insert attempt is rejected without dispatch. Require failed-scope result, zero COMMIT dispatches, and exact prior rows. Confirm validation rejection before database dispatch via a test-only observation. |
| TX-SESSION-ID | Record backend identities via trusted test-only diagnostics (PostgreSQL backend PID, SQL Server session ID), not scoped raw SQL. Assert dedicated, ordinary and observer sessions are distinct while alive. |
| TX-NON-PARTICIPATION | Pause callback after successful insert; ordinary repository writes to a separate disposable table before resuming callback with error. After rollback, only the ordinary row persists. Test native contention separately if needed; do not promise nonblocking writes to conflicting data. |
| TX-VISIBILITY | On a distinct session with documented non-dirty-read isolation, observe that uncommitted change is not returned, or prove that the read waits for finalization under the selected SQL Server isolation setup. After release, assert exact expected rows on both commit and rollback. A deadline alone is not proof of visibility. |
| TX-CANCEL | Suspend after the first acknowledged insert using a barrier, cancel before COMMIT handoff, then wait for a terminal cleanup signal or observed retirement. Assert no COMMIT dispatch, prior rows unchanged, and a subsequent clean transaction on a new dedicated session. Also test the pre-BEGIN cancellation path and the in-flight INSERT path separately. |
| TX-COMMIT-UNKNOWN | With a test-only transport fault or adapter seam that distinguishes accepted dispatch from response loss, prevent acknowledgement after dispatch. Require unknown outcome, exactly one dispatch, no retry, no claim of rollback, and retirement. Observe data separately without asserting absence: the server may have committed. Mark seam-only results as such until reproduced with the real transport. |
| TX-RETIRE | Cover both acknowledged rollback and failed cleanup. Hold the original session identity until retirement is observed; use a new verified session for a positive-control insert and commit. Prove the retired handle is not issued again (a successful follow-up alone is insufficient). |

Retain all ordinary backend regressions and SQLite coverage. Report separate statuses for design validation, fixture setup, and functional run through the public ORM. No test is executable through the new API until that entry point is implemented.
