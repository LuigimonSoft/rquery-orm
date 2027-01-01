# SQLite versioned migrations (#6)

Status: owner-approved design; initial atomicity increment GREEN on e20963118cd362a079eb88b29400ae36a7525ef5 (CI #259, 5/5). Full acceptance remains pending. Refs RQ-RF-010 and RQ-AC-007.

## Proposed contract

Provide an explicit, SQLite-only migration entry point on SqliteConnection. Use main.user_version as the application-owned version ledger (initial version zero); this requires exclusive ownership of that pragma by the migration caller. Existing databases with another versioning scheme must not be adopted implicitly. Accept a complete ordered sequence of trusted, immutable migrations numbered 1 through N (signed 32-bit positive versions). Reject gaps, duplicates and unsupported newer database versions before applying changes. No automatic migration on connect, no automatic downgrade, no implicit destructive changes. The caller explicitly opts in by supplying and invoking reviewed migration SQL. No checksum or historical drift detection in this proposed increment.

Run on the existing serialized native connection and bounded blocking worker. Acquire BEGIN IMMEDIATE before reading the current version, so competing handles cannot both apply the same migration. Apply pending migrations in order, recording main.user_version in the same native transaction as each migration; proposed policy is one transaction per version, retaining earlier committed versions if a later migration fails. Recheck the version under the writer lock before each step. Reject transaction-control statements, ATTACH/DETACH, PRAGMA and operations outside the supported transactional main-schema SQL contract; enforce restrictions at the SQLite statement/authorizer boundary, not by naive keyword splitting. Confirm driver feature availability before selecting the implementation. Do not disable foreign keys. On failure roll back before releasing the reservation; discard the native connection if cleanup fails. Return redacted structured errors with the failed version and error category. No automatic retry of writes. Cancellation before dispatch has no migration effects. After dispatch, the blocking worker may continue through all pending versions even if the awaiting future is dropped. Cancellation does not imply rollback. Wait for or serialize with the in-flight worker before interpreting persisted state or explicitly retrying. An independent connection may observe intermediate committed versions while that worker is running. Preserve existing server APIs and batch semantics.

## Acceptance tests

Use isolated file-backed databases, real SQLite statements and exact persisted state after close/reopen.

1. Apply version 1 creating a table and inserting a control row; apply the same complete list twice; verify exactly one row and version 1.
2. Apply version 2 containing valid DDL/DML followed by an invalid statement. Verify version 1, original rows and absence of the new schema object after reopening. Apply corrected version 2 successfully.
3. Open a database at version 3 with a supported list ending at version 2; reject without modifying schema or data.
4. Reject duplicate, missing, zero and out-of-order migration versions before any mutation.
5. Reject transaction escape and version tampering (including comments, multiple statements and quoted identifiers); verify no partial commit. Exercise a legitimate trigger containing semicolons to avoid naive splitting.
6. Verify FK violation and deferred FK commit failure roll back schema/data/version; verify safe reuse.
7. Coordinate two independent file handles attempting the same migration; verify bounded contention and exactly-once committed data, with no automatic write retry.
8. Verify redacted errors and cancellation before/after dispatch using deterministic synchronization where needed.

## Delivery gate

Owner review of version ledger, API and SQL restrictions before implementation. Establish a compilable functional RED, then GREEN without weakening assertions. Run the migration integration target explicitly on Ubuntu/macOS/Windows, existing SQLite contracts, server regressions and SonarQube. Record exact head/run evidence. Do not merge or close #6 based on this proposal.

## Independent review follow-up

Seven P2 threads remain open. Address each with executable evidence, exact-head CI and independent revalidation before resolution. Current increment: foreign-key enforcement must be enabled on the reserved handle before migration/ledger advancement; reject disabled enforcement without changing legacy batch behavior. Test immediate Apply and deferred Commit constraint failures, exact durable state and recovery. RED first, then await Dot's verification and authorization before GREEN.

Remaining increments: main ALTER variants; durable ledger ownership and sequence; trusted SQL including triggers; independent writer contention; cancellation; cleanup/discard and error redaction. No merge or release until all acceptance gates are satisfied.

## Ledger coverage increment

FK enforcement GREEN verified at 803508e3b6a7f946b35688742c17e4fc7a7f9d09 (CI #263); independently revalidated and original FK thread resolved. Six P2 threads remain. Add durable one-call partial success, corrected retry, unsupported preseeded versions and invalid sequence tests, plus public ledger ownership documentation. No functional implementation change or artificial RED; classify as coverage if exact-head CI passes. Await Dot verification and independent review.

## Cancellation and cleanup follow-up

Cancellation independently revalidated at 54442963ef7bf06ad917e76bbb67b1ef3c87f279 (CI #275); the owner authorized resolution of the cancellation thread. Four of seven P2 threads are resolved. Rollback/discard waiter evidence remains in the cleanup finding. Exercise a real active migration transaction, isolated native rollback failure, structured redacted primary and cleanup errors, queued operations observing an unusable handle, and exact reopened state. No artificial RED; await exact-head CI and independent review.
