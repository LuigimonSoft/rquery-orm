# SQLite transaction-scoped repository operations (#6)

Status: owner-approved callback API; functional RED verified on CI #235 at 6203d6072d2a1fbd67588d53f68308c9f5572548. Atomicity GREEN verified on CI #237 at b8744a8588948b75f919f1041879618f95cf3708. Private boundary coverage added for the three remaining review threads; awaiting CI and independent review.

Baseline: 7383a77cef079be6c0af931639412ecbff769989 (PR #24, CI #230).

## Contract

Add a SQLite-only asynchronous callback scope with typed repositories bound to the same native connection. Returning Ok requests commit; returning Err requests rollback and propagates the operation error. Commit success must be observed before returning Ok. If rollback fails, discard the native connection before releasing its reservation. Return SqliteTransactionError::Cleanup with the original error as its source and the redacted SQLite error code (if available); an ordinary operation on a discarded clone returns SqliteBatchError::Unusable, while repeated close remains idempotent. Successful rollback returns the original error unchanged. A caught statement error permits additional writes only if SQLite remains in a native transaction; implicit rollback invalidates the scope, and returning Ok then fails with Inactive.

API: SqliteConnection::transaction with a higher-ranked callback returning a boxed Send future, borrowing a SqliteTransaction context; SqliteTransaction::repository<T>() returns a lifetime-bound facade initially supporting insert_async. Do not add required methods to existing repository traits, change DatabaseRef variants, or change MSSQL/PostgreSQL behavior. Reuse explicit-key entity validation, SQL generation and bound parameters. No nested transactions, savepoints, migrations, pooling or releases.

Reserve the connection for the entire scope, including cleanup. Ordinary shared-handle operations wait; scoped operations must not reacquire the reservation. Acquire bounded blocking-worker permits per native operation, not for the entire callback. Do not allow a scoped repository to escape. BEGIN IMMEDIATE acquires a writer reservation using the existing two-second SQLite busy timeout; BEGIN and COMMIT errors expose a redacted error code and no write is retried. Direct ordinary reentry on the reserved connection returns Reentrant before acquiring the mutex; nested callbacks on the same task (including a distinct handle) return Nested. Task-local detection does not propagate to spawned tasks: a callback must not await tasks that depend on its reserved connection. Ordinary independent callers wait. Dispatched scoped writes may finish after their individual future is dropped; a surviving callback may commit such writes. Later operations and finalization drain dispatched writes in order. Cancellation or panic/unwind before commit handoff triggers rollback (or discard if cleanup cannot execute); after commit handoff the outcome may be committed. Runtime shutdown may discard instead of rollback; process abort is out of scope. No automatic retry.

## Executable acceptance plan

Use isolated temporary files and derived Parent and Child entities with explicit integer keys, physical PKs and an enforced immediate FK. SQL batches are fixture setup only.

- Commit: insert parent 1 and child 10 referencing 1 through typed scoped insert_async. Close and reopen; assert exact entities and cardinalities using existing SELECT.
- Rollback: retain a previously committed control row, insert parent successfully, then insert a well-formed child referencing nonexistent parent 999. Assert SQLite INSERT execution failure, no new rows, control unchanged, and successful subsequent valid writes on the same connection. Close/reopen and check persistence. Positive control uses the same child shape with corrected FK.
- Isolation: after the parent insertion, an ordinary repository on a clone of the same Arc attempts a write. Use explicit synchronization to establish that it is waiting on the reservation, not merely spawned. Trigger FK failure, finish rollback, then allow the independent writer to finish. Reopen and verify only the independent and control rows survive.
- Cancellation before commit dispatch: cancel after a confirmed insert, and separately while an insert is dispatched; cleanup must finish before ordinary reuse. Verify no transaction rows persist.
- Cancellation after commit dispatch: synchronize at actual worker handoff, cancel the awaiting consumer, permit the commit to complete, verify persisted rows and safe connection reuse. Never claim cancellation implies rollback after handoff.
- Cancellation during BEGIN and failed commit/rollback: resolve native autocommit state before release; discard on failed cleanup. Test with private synchronization/fault injection where needed.
- Existing execute_batch contract remains unchanged: incomplete batches roll back, complete trusted batches can commit. Coverage for this API is not proof of typed transaction support.

## Delivery gate

First establish a compilable functional RED demonstrating missing atomicity using real typed writes, not a missing method, panic, artificial error or infrastructure failure. If a minimal API scaffold is needed, distinguish it explicitly from the fix. Record the exact SHA, test name, run and observed behavior before GREEN. Run actual SQLite contracts on Linux, macOS and Windows, server regressions and SonarQube. Independent review of the current head is required before merge. No merge or release at this stage.

## Review coverage and remaining acceptance gaps

The original RED assertions are unchanged. Added file-backed tests for caught FK/ABORT versus implicit rollback, a caller-defined error and direct reentry/nesting, queued same-handle read/write isolation, cancellation after a confirmed insert and panic/unwind, deferred FK COMMIT failure, and BEGIN IMMEDIATE contention with an independent handle. Existing batch and server paths remain regression targets.

Private boundary tests invoke the actual callback API using isolated file-backed fixtures and typed repositories. Per-connection, test-only worker gates signal at the dispatched worker entry or before native rollback; no sleeps establish ordering. A per-connection test semaphore permits deterministic exhaustion at COMMIT admission without starving unrelated tests. The native ROLLBACK boundary can inject a redacted driver-shaped failure while leaving a real transaction active, exercising the existing physical discard path (not a real environmental rollback failure). No test hook or public API is present in release builds.

- Dual failures: immediate FK plus rollback failure, custom callback error plus rollback failure, deferred FK COMMIT plus rollback failure. Inspect the primary error and cleanup code, verify no private driver diagnostic, queue typed write/SELECT/batch/close while cleanup is paused, then require Unusable for all operations except idempotent close. Reopen to assert exact surviving rows.
- Cancellation: admission before dispatch, dispatched BEGIN, dispatched INSERT, COMMIT permit blocked before handoff, and dispatched COMMIT. Explicit worker gates and polled queued futures distinguish boundaries. Reopen and assert persisted controls and safe reuse.
- Dropped scoped INSERT: a surviving callback either issues another INSERT or returns Ok directly; the dispatched operation must drain before the following operation or COMMIT. Reopen to verify completed writes.
- Reservation during cleanup: poll write, SELECT, batch and close before releasing a paused INSERT and again during paused rollback. On success, queued operations execute only after rollback; on failure they see the discarded state. Existing public integration tests still cover callback unwind and normal atomicity.

These private tests run in the general lib job and explicitly in all SQLite matrix jobs. Runtime shutdown and process abort are not exercised; shutdown may discard rather than roll back, and process abort remains outside the contract. Full acceptance still requires current-head CI and independent review; no merge or release is requested.
