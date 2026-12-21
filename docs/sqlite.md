# SQLite guide

## Status and installation

This guide describes Unreleased development source at `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`, not a published package. See [README](../README.md) and [changelog](../CHANGELOG.md).

```toml
[dependencies]
rquery-orm = { path = "../rquery-orm" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
anyhow = "1"
```

Adjust the path. ORM manifest 0.1.0 uses local macro 1.1.0, Rust edition 2021 and rusqlite 0.32.1 with bundled SQLite. All three drivers are included; there are no independent backend-selection Cargo features. The edition is not an MSRV declaration. Minimum Rust and SQLite compatibility policies are not established here. Matching registry version numbers do not establish Unreleased availability. Exhaustive matches on `DbKind` and `DatabaseRef` must handle `Sqlite` or a wildcard.

For reproducibility, use the exact baseline checkout linked below and retain its Cargo.lock when verifying the ORM itself. A consumer path dependency does not automatically inherit that lockfile; retain the consumer's own resolved lockfile. The matching macro is built from the checked-in source at exact version 1.1.0; rusqlite is pinned to 0.32.1. Publish the matching macro before any future ORM release. Under pre-1.0 SemVer the next release containing the new enum variants should be at least 0.2.0; this is not a release announcement.

## Connections and concurrency

`connect_sqlite` opens file databases (creating the file if necessary) or isolated `":memory:"` databases. Independent memory connections do not share data; cloned handles share a native connection. Empty paths are rejected and URI interpretation is disabled in the reviewed contract. No dedicated read-only or open-existing-only API is exposed. Connection errors are typed.

Explicit `close().await` invalidates shared handles and supports deterministic resource release. Repeated close is supported; operations requiring a usable connection fail after close. Last-handle destruction is asynchronous. The native connection is serialized, with bounded blocking workers (eight global jobs in the reviewed implementation, not a configurable pool). Independent file connections follow native locking rules. Foreign keys are enabled initially; trusted PRAGMA statements may change native state.

Initial busy timeout is 2,000 ms per connection. To change it before work, use trusted SQL:

```rust
connection.execute_batch("PRAGMA busy_timeout = 1000;").await?;
```

Zero disables the busy handler. Other connections are unaffected; reopening restores the default. This is not a complete-operation deadline and does not provide automatic write retries. A dispatched operation may complete after cancellation. Trusted `execute_batch` is suitable for schema initialization, not untrusted SQL or versioned migrations. Unfinished native transactions require cleanup before reuse; failed cleanup can invalidate the connection.

## Entity mapping and explicit-key CRUD

SQLite mapping is opt-in via `#[table(name = "Records", sqlite)]`. Named and prefixed mapping are supported. `FromSqliteRow` supports borrowed `SqliteRow`; native rows cannot outlive their statement. Execution materializes owned values before caller-side mapping. Ignored non-key fields and relations use `Default`, not automatic hydration. Manual mappings must provide coherent metadata and values.

The SQLite opt-in is additive: server-only derives do not require it. Generated metadata is scoped per entity type to avoid name collisions. Manual implementations must supply the named and prefixed mapping required by the selected terminal; implementing a server mapping alone does not establish SQLite support. The mapping and persistence hooks are separate contracts.

```rust
use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity,
    GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, Clone)]
#[table(name = "Records", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(connection) = connect_sqlite(":memory:").await?
    else { unreachable!("connect_sqlite returns the SQLite backend"); };
    connection.execute_batch(
        "CREATE TABLE Records (Id INTEGER PRIMARY KEY, Label TEXT NOT NULL);"
    ).await?;
    let repo = GenericRepository::<Record>::new(DatabaseRef::Sqlite(connection.clone()));
    let mut record = Record { id: 7, label: "O'Connor".into() };
    repo.insert_async(&record).await?;
    let inserted = repo.get_by_key_async(SqlParam::I32(7)).await?.expect("inserted record");
    assert_eq!(inserted.label, "O'Connor");
    record.label = "Updated".into();
    repo.update_async(&record).await?;
    let updated = repo.get_by_key_async(SqlParam::I32(7)).await?.expect("updated record");
    assert_eq!(updated.label, "Updated");
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert!(repo.get_by_key_async(SqlParam::I32(7)).await?.is_none());
    drop(repo);
    connection.close().await?;
    Ok(())
}
```

This assembled example has not been independently compiled. Use a temporary file for persistence across reopen.

### INSERT and UPDATE

Ordinary writes require explicit non-identity keys, present, eligible and non-NULL. Metadata and hook names must be unique under ASCII case-insensitive comparison. INSERT uses `sqlite_insert_values`; UPDATE uses `sqlite_update_values`. Default hooks do not establish SQLite support. Derive exclusion flags apply. Identifiers are quoted and values bound. INSERT OR ABORT and UPDATE OR ABORT override schema conflict policies. UPDATE binds writable non-key values followed by all key parts in metadata order, never assigning keys in SET. At least one writable non-key column is required. Missing-row UPDATE and identical assignments succeed. Ordinary INSERT is not upsert or returning-id.

The named hooks associate each column with its own bound value, not with a position in the metadata list. Duplicate hook column names (including ASCII case variants) are rejected as `DuplicateColumn`; do not silently deduplicate them. Every metadata key must have exactly one corresponding non-NULL hook value. INSERT requires keys eligible for INSERT; UPDATE requires keys eligible for UPDATE (including exclusion by `ignore_in_update`). Identity keys are not eligible for these ordinary writes. UPDATE preserves the association of each non-key name with its value and locates key values by name, even when hook order differs from metadata order. Missing or ineligible key parts are errors, not permission to omit predicates.

Physical PRIMARY KEY or UNIQUE constraints on the complete key are necessary for uniqueness; metadata does not create constraints. Direct affected-row counts exclude additional trigger effects. A multiple-row error after execution does not guarantee rollback; rows may already have changed and committed. BEFORE triggers using RAISE(IGNORE) can suppress writes. Triggers are outside the no-overwrite guarantee.

### DELETE

Scalar DELETE requires exactly one explicit non-identity key and non-NULL bound value. It does not invoke instance validation or persistence hooks; INSERT/UPDATE exclusion flags do not govern the supplied scalar value. Missing or repeated DELETE is a successful no-op. Zero direct changes does not prove absence; triggers may suppress deletion. Cascades and triggers may affect additional rows. Physical uniqueness and post-execution affected-row limitations apply.

Simple entity DELETE supports i32, String and UUID extraction through `FromRowNamed::sqlite_dictionary_key` and its key-kind hook. Optional keys are unsupported even when populated. Manual hooks must be coherent; the ORM cannot establish semantic truthfulness. Qualified types and supported aliases follow derive contracts; arbitrary String aliases are not guaranteed to compile. INSERT-only exclusion does not prevent entity DELETE; relevant UPDATE predicate exclusion does.

Composite entity DELETE obtains all eligible explicit non-NULL key parts through `sqlite_update_values`, with exactly one matching bound value per key. Non-key entries do not enter the predicate; a key-only hook suffices. Supported non-NULL SqlParam variants may be used. Neither form invokes instance validation or the legacy entity DELETE SQL builder.

Entity DELETE rejects keyless metadata, identity keys and keys excluded by `ignore_in_update`. For a simple key, the declared key kind and extracted value must agree; an unsupported kind, absent extraction or inconsistent value is an error, not a successful missing-row deletion. For composite keys, all metadata key names must be unique under ASCII case-insensitive comparison and every key must occur exactly once in the named hook with a non-NULL value. Missing, duplicate or NULL key parts are errors before DELETE execution. Non-key hook values are not used to build the predicate. These preconditions do not imply validation of arbitrary side effects in manual hooks. Both forms propagate DELETE execution failures and direct affected-row errors; neither guarantees rollback of a completed write.

## Lookup and generated keys

Scalar lookup requires exactly one metadata key; keyless and composite metadata are rejected before execution. Returns mapped entity or None, propagating errors. Without physical uniqueness, a matching row is unspecified. Equality follows affinity and collation; NULL equality does not match. SELECT identifier restrictions can differ from quoted write identifiers.

The scalar terminal is `get_by_key_async(SqlParam)`. It uses the sole metadata key, not a partial composite predicate. A NULL argument follows SQL equality semantics and is not a match. Use trusted identifiers representable by the SELECT renderer; quoting support in INSERT/UPDATE/DELETE does not imply support for names requiring quoting in lookup. A successful `None` is distinct from a preparation, execution or mapping error.

Composite lookup uses SELECT with every key component:

```rust
use rquery_orm::{QueryExecutor, SqlParam};
use rquery_orm::query::Expr;
let record = repo.Select().Where(
    Expr::Col("Records.PartA".into()).eq(Expr::Param(SqlParam::I32(7)))
        .and(Expr::Col("Records.PartB".into()).eq(Expr::Param(SqlParam::Text("O'Connor".into()))))
).to_single_async().await?;
```

Caller supplies all predicates; `to_single_async` is not a duplicate detector. Use a physical composite constraint and `to_list_async` when cardinality matters. PostgreSQL and SQL Server retain historical first-key scalar lookup/DELETE, not complete composite behavior.

```rust
let generated_id: i64 = repo.insert_returning_id_async(&entity).await?;
```

Separate SQLite terminal: opted-in entity, exactly one identity key, ordinary main or temp ROWID table, sole INTEGER PRIMARY KEY aliasing ROWID. Prefer i64 for full range. Hook omits identity and unshadowed rowid, _rowid_, oid aliases even if NULL; real non-key columns with those names remain writable. Empty hook uses DEFAULT VALUES. INSERT OR ABORT ... RETURNING yields direct inserted key after statement completion; no last_insert_rowid fallback. Suppressed inserts and constraints return errors, input entity is unchanged. Attached schemas, views, virtual tables and non-ROWID configurations are outside scope. AFTER triggers changing or deleting the key are outside the guarantee. Servers reject this terminal.

## Queries and filters

SQLite uses numbered bound values. Identifiers, aliases and OrderBy fragments must be trusted. `try_to_sql` is checked; legacy infallible generation does not provide the same validation. SELECT execution requires compatible dialect and database handle and read-only statements. `to_single_async` preserves Top(0), rejects negative limits and caps other limits at one; servers historically override to Top(1).

INNER and LEFT JOIN are supported by checked paths; RIGHT and FULL rejected. Both entities require SQLite opt-in. Required pairs use t_ and u_ projections. Optional-right LEFT JOIN uses `to_list_optional_right_async`, an independent presence marker, and right key metadata even at Top(0). Absent row is None; matched NULL keys are mapping errors. `__rquery_presence` is reserved. Documented view and WITHOUT ROWID cases do not require ROWID. Self joins with aliases are not introduced by this contract.

Dictionary terminals `ToDictionaryKeyIntAsync`, `ToDictionaryKeyGuidAsync`, `ToDictionaryKeyStringAsync` require one eligible key. Filters and limits precede collection. Duplicate decoded keys return redacted `DictionaryError`, not overwrite. Invalid metadata is rejected even at Top(0). HashMap order is unspecified. Server dictionary execution remains unimplemented.

The requested dictionary key type must match the entity key kind (i32, UUID or String); optional keys and composite keys are not eligible. Manual mapping must supply coherent key-kind and extraction hooks, not merely a convertible value. Duplicate decoded keys are rejected even if distinct stored representations decode to the same key. Qualified types and supported aliases follow the derive contract; arbitrary String aliases are not guaranteed to compile with generated server mapping. The optional-right join requires a valid LEFT JOIN and rejects missing joins, unsupported join kinds and negative limits; its presence marker is independent of right-side key values. Do not use the reserved alias for application projections.

## Types and portability

| Rust | SQLite | Contract |
|---|---|---|
| i32 / i64 | INTEGER | Strict range conversion |
| bool | INTEGER | 0 or 1 only |
| String | TEXT | Valid text |
| UUID | TEXT | Valid representation |
| Decimal | TEXT | Exact parsing; REAL rejected |
| NaiveDateTime | TEXT | No timezone metadata |
| Binary | BLOB | Preserve bytes |
| Option | NULL or corresponding type | Absence distinct from conversion errors |

Use TEXT affinity for Decimal to avoid numeric coercion. Naive datetime decoding accepts documented space/T separators and optional fractional seconds. Missing columns, unexpected NULL, malformed values, incompatible storage classes and overflow are mapping errors. UUID, Decimal and NaiveDateTime bind using Rust Display text. With BINARY collation, case, scale and datetime formatting may distinguish otherwise decodable values. Use consistent encoding or explicit text predicates. Native affinity and collation apply. No universal cross-engine range, precision, timezone or conversion equivalence is established.

Bound UUID text is lowercase and hyphenated; Decimal text preserves scale; NaiveDateTime Display uses a space separator and fractional seconds when applicable. Decoding an alternate valid representation does not normalize stored data. For example, `1.20` and `1.200`, upper- and lowercase UUID text, and space- versus T-separated datetime text can decode successfully yet compare differently under TEXT affinity and BINARY collation. Strict mapping rejects malformed text, wrong storage classes, unexpected NULL and overflow rather than silently coercing them. Named and prefixed mapping apply the same conversion contract. Mapping errors must not disclose raw stored values.

## Transactions

`SqliteConnection::transaction`, `SqliteTransaction::repository<T>()` and `SqliteTransactionRepository::insert_async` expose scoped explicit-key INSERT only. No full CRUD, returning-id, nested transactions or savepoints in this facade.

```rust
connection.transaction(|tx| {
    Box::pin(async move {
        let repo = tx.repository::<Record>();
        repo.insert_async(&Record { id: 1, label: "First".into() }).await?;
        repo.insert_async(&Record { id: 2, label: "Second".into() }).await?;
        Ok(())
    })
}).await?;
```

Requires existing schema and nonconflicting keys; fragment not separately compiled. Scoped repository cannot escape callback. Ok requests commit, Err rollback. Success requires observed commit success. BEGIN IMMEDIATE reserves connection through callback and cleanup. Shared handles wait; scoped operations reuse reservation. Worker permits are per native operation. Ordinary reentry and same-task nested callbacks (including distinct handles) are rejected. Task-local detection does not automatically propagate to spawned tasks: do not await tasks depending on the reserved connection.

Successful rollback propagates original error. Failed cleanup discards connection before release; cleanup error retains original error as source and documented redacted native code when available. Caught statement errors allow further writes only while native transaction remains active. Implicit rollback invalidates scope; returning Ok cannot report commit success. No automatic BEGIN/COMMIT retries.

Cancellation or unwind before commit handoff initiates rollback or discard. After handoff commit may occur despite cancellation. Dropped scoped write futures may finish and be committed if callback survives. Finalization drains dispatched work in order. Runtime shutdown may require discard; process abort is outside cleanup contract. Native server transactions do not establish an equivalent common ORM facade.

## Validation and errors

The validation paths are distinct:

| Path | Contract |
|---|---|
| Direct `Validatable::validate()` | Returns the original `Result<(), Vec<String>>`; original messages remain available to the caller. |
| Ordinary `GenericRepository::insert_async` / `update_async` | All three engines reject any validator Err, even an empty vector, before repository write execution. `EntityValidationError::Rejected` has fixed Display `Entity validation failed` and no original messages as source. |
| SQLite `insert_returning_id_async` | Separate returning-id validation category `Validation`; not the ordinary typed rejection contract. Unsupported backend rejection is separate. |
| `SqliteTransactionRepository::insert_async` | Existing transaction-scoped validation behavior retains joined validator messages; earlier scoped operations may already have executed. Callback outcome and native transaction state govern rollback. |
| SQLite DELETE | No instance validation. |

Ordinary validation does not rule out arbitrary validator side effects. Direct or scoped validator messages must not be assumed safe to log.

### Public error catalogue

Handle errors according to the operation, not by matching arbitrary message text. The public error families cover connection lifecycle (`SqliteConnectionError`), checked query generation and execution, named/prefixed row mapping, dictionary collection (`DictionaryError`), ordinary INSERT (`SqliteInsertError`), UPDATE, DELETE, returning-id, trusted batch execution and transaction scope/cleanup. `EntityValidationError` is shared by ordinary repository INSERT/UPDATE across engines. These families are distinct; this is an operation-oriented catalogue, not an exhaustive list of enum variants.

Ordinary SQLite explicit-key INSERT distinguishes `SqliteInsertError::Busy` (native primary BUSY) and `SqliteInsertError::ConstraintViolation` (native primary CONSTRAINT, including extended constraint codes). These categories are redacted and do not retain the native error as source. LOCKED is not established as Busy by this contract. Do not generalize these categories to returning-id, UPDATE, DELETE or scoped INSERT. Transaction reentry, nesting, inactive scope and cleanup failures are separate from ordinary INSERT classification. Mapping failures are not missing rows; affected-row failures are not rollback guarantees.

Redaction is not a universal guarantee for application logs or all database errors. AC-008 is not accepted by this guide.

## Schema and migrations

Application supplies physical schema and constraints. Trusted constant SQL batches may initialize schema. No public versioned migration API is available. CREATE TABLE prototype tests are not migration acceptance; pending work is not supported functionality.

## Cross-backend capabilities

| Operation | SQLite | PostgreSQL | SQL Server |
|---|---|---|---|
| Ordinary explicit CRUD, simple lookup, filters | Supported | Supported | Supported |
| Composite INSERT/UPDATE/entity DELETE | Supported under contract | Existing contract | Existing contract |
| Scalar composite lookup/DELETE | Rejected | Historical first-key | Historical first-key |
| Complete composite DSL lookup | Supported | Equivalent test not verified | Equivalent test not verified |
| SQLite returning-id | Eligible integer keys | Rejected | Rejected |
| SQLite optional-right | Supported | Not supported API | Not supported API |
| Dictionary execution | Eligible keys | Unimplemented | Unimplemented |
| Scoped INSERT transaction | Supported | Equivalent ORM API not established | Equivalent ORM API not established |
| Full scoped CRUD | Not exposed | Not established | Not established |
| Ordinary typed validation | Supported | Supported | Supported |

## Verification evidence

Existing postmerge [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) at `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`: 5/5 successful jobs, Sonar Quality Gate PASSED. No new execution for this draft.

| Job | Result | Log |
|---|---|---|
| SQLite Linux | SUCCESS | [157070205738](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982/job/157070205738) |
| SQLite macOS | SUCCESS | [157070205505](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982/job/157070205505) |
| SQLite Windows | SUCCESS | [157070205678](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982/job/157070205678) |
| Servers | SUCCESS | [157070205070](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982/job/157070205070) |
| Sonar | SUCCESS | [157071748600](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982/job/157071748600) |

| Executed SQLite suite | Linux | macOS | Windows |
|---|---:|---:|---:|
| unit_sqlite_query | 10 | 10 | 10 |
| Selected private transaction boundaries | 10 | 10 | 10 |
| it_sqlite_connection | 11 | 11 | 10 |
| it_sqlite_mapping | 5 | 5 | 5 |
| it_sqlite_entity | 8 | 8 | 8 |
| it_sqlite_query_execution | 10 | 10 | 10 |
| it_sqlite_dual_query | 7 | 7 | 7 |
| it_sqlite_dual_optional | 6 | 6 | 6 |
| it_sqlite_dictionary | 22 | 22 | 22 |
| it_sqlite_insert | 34 | 34 | 34 |
| it_sqlite_get_by_key | 12 | 12 | 12 |
| it_sqlite_update | 20 | 20 | 20 |
| it_sqlite_delete | 13 | 13 | 13 |
| it_sqlite_delete_entity | 20 | 20 | 20 |
| it_sqlite_insert_returning_id | 20 | 20 | 20 |
| unit_sqlite_create_table_prototype | 8 | 8 | 8 |

Zero failures in listed executions. Private transaction selector filters one test per OS; not full library execution. Connection count difference not independently explained. Nine public transaction cases per OS are included in INSERT counts: commit/reopen, FK rollback, caught errors/implicit rollback, reentry/nesting, shared reservation, cancellation/unwind, commit failure/reuse, contention and busy timeout/reset. Do not double-count these 27 executions. Prototype counts do not establish public migration support.

Real server services: `it_pg` 10/10 and `it_mssql` 11/11. Workflow service configurations specify PostgreSQL 16 and SQL Server 2022; exact runtime versions were not independently checked in this run. Workflow explicitly runs ignored integration tests. Existing regression sources include ordinary queries/writes, simple and composite key behavior, backend rejection and validation. Suite success is not equivalent common acceptance.

| Area | Evidence | Gap |
|---|---|---|
| CRUD | Executed regression suites | No common fixture and final-state oracle |
| Filters | Real queries | Equivalent SQL-looking text, LIKE/IN and parameter order not verified across servers |
| Keys | Existing simple/composite cases | Complete-predicate server lookup not verified; scalar semantics differ |
| Transactions | SQLite public/private suites | Equivalent server ORM facade not established |
| Types | Strict SQLite mapping | Cross-engine conversion equivalence not verified |
| Validation | Ordinary common contract | Not complete structured-error acceptance |
| Migrations | Prototype tests | No public API or acceptance |

Historical RED/GREEN milestones in [contract history](../tests/sqlite_contract/README.md) and [transaction contract](../tests/sqlite_contract/transactions.md) are not current failures or substitutes for current evidence. Missing equivalent tests do not prove failure. New assembled examples remain uncompiled.

## References and acceptance

Exact [baseline tree](https://github.com/LuigimonSoft/rquery-orm/tree/f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b). Compare [manifest](../Cargo.toml), [exports](../src/lib.rs), [connections](../src/db.rs), [repository](../src/repository.rs), [generic repository](../src/infrastructure/generic_repository.rs), [SQLite](../src/sqlite.rs), [transactions](../src/sqlite/transaction.rs), [mapping](../src/sqlite_mapping.rs), [query](../src/query.rs), [derive](../rquery-orm-macros/src/lib.rs), [tests](../tests/), [PostgreSQL](../tests/it_pg.rs), [SQL Server](../tests/it_mssql.rs), and [workflow](../.github/workflows/ci.yml).

This guide contributes to RF-012 and AC-009 inventory. It does not close either requirement, AC-008 or [issue #6](https://github.com/LuigimonSoft/rquery-orm/issues/6), authorize release or expand the ORM contract.
