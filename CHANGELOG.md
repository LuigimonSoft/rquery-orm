# Changelog

## Unreleased

### Breaking changes

- Ordinary `GenericRepository::insert_async` and `update_async` now return a
  redacted `rquery_orm::EntityValidationError::Rejected` on SQLite, PostgreSQL,
  and SQL Server. Downcast the returned error to this type instead of matching
  validator messages. Direct `Validatable::validate()` and native database
  errors are unchanged.

- `DbKind` and `DatabaseRef` now include a `Sqlite` variant. Downstream
  exhaustive matches must add the SQLite arm or a wildcard, even when only
  SQL Server or PostgreSQL are used. Under pre-1.0 SemVer, the next release
  containing this change should be at least 0.2.0 (current version: 0.1.0).
  No release or package publication is performed by this milestone.

### Added

- Checked SQLite SELECT dialect and numbered bound parameters.
- Async SQLite connection lifecycle for files and isolated in-memory databases,
  with typed connection errors, foreign keys enabled by default and bounded
  lock contention, explicit asynchronous close and shared-handle invalidation.
- Entity derive opts into SQLite named and prefixed mapping with the table
  attribute sqlite, including optional joined entities. Entity metadata is scoped per type to avoid name collisions.
- Macro 1.1.0 is built from the checked-in source; publish it before the ORM
  release. Generated SQLite mapping requires the matching ORM API.
- Strict named and prefixed SQLite scalar row mapping, with exact Decimal,
  nullable values and redacted typed conversion errors.
- SQLite connection and dialect contracts on Linux, macOS and Windows.

- SQLite single-entity SELECT execution and bound parameters for all SqlParam
  variants through GenericRepository, with opt-in entity mapping.

- SQLite DualQuery with prefixed mapping and an additive optional-right LEFT
  JOIN terminal, preserving required-pair and legacy SQL APIs.

- SQLite dictionary terminals for single i32, UUID and String keys, with
  typed validation and duplicate-key rejection.

- SQLite explicit-key INSERT via the existing Crud API, with bound values,
  single-row execution and typed redacted errors.

- SQLite simple-key lookup through the existing get_by_key_async API,
  rejecting keyless and composite metadata before execution while preserving
  server behavior.

- SQLite explicit-key UPDATE through the existing Crud API, with bound
  non-key assignments, a successful missing-row no-op and redacted errors.

- SQLite explicit-key DELETE by key through the existing Crud API, with
  bound parameters, missing-row no-op and redacted errors.

- SQLite explicit-key DELETE by entity for i32, String and UUID keys,
  delegating to the existing bound DELETE by key terminal.

- SQLite-only generated integer INSERT via the additive inherent
  insert_returning_id_async terminal, returning the direct inserted i64 key.

- SQLite explicit composite-key INSERT through the existing Crud API;
  every key part must be present, non-NULL and non-identity. Composite
  lookup and scalar DELETE by key remain unsupported.

- SQLite explicit composite-key UPDATE through the existing entity terminal;
  all key parts are bound in the predicate, never in SET. Existing direct
  affected-row and missing-row semantics are unchanged.

- SQLite explicit composite-key DELETE by entity through the existing Crud
  terminal and named update values hook, preserving single-key extraction
  and the existing DELETE worker's direct-row semantics.

### Limitations

- SQLite other generated-key forms, other entity DELETE key types and explicit transaction APIs
  are not yet supported. This is an incremental development milestone.
