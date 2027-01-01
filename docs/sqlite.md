# SQLite guide

## Status and installation

This guide describes Unreleased development source at `c65409b6408db087d392428cd067afc84a268da8`, not a published package. See [README](../README.md) and [changelog](../CHANGELOG.md).

```toml
[dependencies]
rquery-orm = { path = "../rquery-orm" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
anyhow = "1"
tiberius = { version = "0.12.3", default-features = false, features = ["native-tls", "tds73", "chrono", "rust_decimal"] }
tokio-postgres = { version = "0.7", features = ["with-uuid-1", "with-chrono-0_4", "with-serde_json-1"] }
```

The checked-in `Entity` derive also emits SQL Server and PostgreSQL row-mapping methods that reference `tiberius::Row` and `tokio_postgres::Row` directly in the consumer, including for SQLite-opted-in entities. Declare both driver crates directly in this consumer manifest; the version constraints and features above match the development ORM manifest. The frozen verification lock contains tiberius 0.12.3 and tokio-postgres 0.7.13; this does not pin a separately resolved consumer lock or imply use of either remote backend.

Adjust the path. ORM manifest 0.1.0 uses local macro 1.1.0, Rust edition 2021 and rusqlite 0.32.1 with bundled SQLite. All three drivers are included; there are no independent backend-selection Cargo features. The edition is not an MSRV declaration. Minimum Rust and SQLite compatibility policies are not established here. Matching registry version numbers do not establish Unreleased availability. Exhaustive matches on `DbKind` and `DatabaseRef` must handle `Sqlite` or a wildcard.

For reproducibility, use the exact baseline checkout linked below and retain its Cargo.lock when verifying the ORM itself. A consumer path dependency does not automatically inherit that lockfile; retain the consumer's own resolved lockfile. The matching macro is built from the checked-in source at exact version 1.1.0; rusqlite is pinned to 0.32.1. Publish the matching macro before any future ORM release. The published ORM 1.0.0 is the compatibility baseline, not the development manifest version. The new enum variants are a breaking change for exhaustive matches; a 2.0.0 ORM release is proposed for owner review, not approved or announced.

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

This assembled example has not passed independent compile verification (HOLD). An isolated compile-only observation of the earlier dependency block reported E0433 at the `Entity` derive; the unresolved name was not retained. The direct dependency requirements above follow from the checked-in macro source, not from a demonstrated causal fix, and successful standalone compilation remains unverified. Use a temporary file for persistence across reopen.

### INSERT and UPDATE

Ordinary writes require explicit non-identity keys, present, eligible and non-NULL. Metadata and hook names must be unique under ASCII case-insensitive comparison. INSERT uses `sqlite_insert_values`; UPDATE uses `sqlite_update_values`. Default hooks do not establish SQLite support. Derive exclusion flags apply. Identifiers are quoted and values bound. INSERT OR ABORT and UPDATE OR ABORT override schema conflict policies. UPDATE binds writable non-key values followed by all key parts in metadata order, never assigning keys in SET. At least one writable non-key column is required. Missing-row UPDATE and identical assignments succeed. Ordinary INSERT is not upsert or returning-id.

The named hooks associate each column with its own bound value, not with a position in the metadata list. Duplicate hook column names (including ASCII case variants) are rejected as `DuplicateColumn`; do not silently deduplicate them. Every metadata key must have exactly one corresponding non-NULL hook value. INSERT requires keys eligible for INSERT; UPDATE requires keys eligible for UPDATE (including exclusion by `ignore_in_update`). Identity keys are not eligible for these ordinary writes. UPDATE preserves the association of each non-key name with its value and locates key values by name, even when hook order differs from metadata order. Missing or ineligible key parts are errors, not permission to omit predicates.

Physical PRIMARY KEY or UNIQUE constraints on the complete key are necessary for uniqueness; metadata does not create constraints. Direct affected-row counts exclude additional trigger effects. A multiple-row error after execution does not guarantee rollback; rows may already have changed and committed. BEFORE triggers using RAISE(IGNORE) can suppress writes. Triggers are outside the no-overwrite guarantee.

### DELETE

Scalar DELETE requires exactly one explicit non-identity key and non-NULL bound value. It does not invoke instance validation or persistence hooks; INSERT/UPDATE exclusion flags do not govern the supplied scalar value. Missing or repeated DELETE is a successful no-op. Zero direct changes does not prove absence; triggers may suppress deletion. Cascades and triggers may affect additional rows. Physical uniqueness and post-execution affected-row limitations apply.

Simple entity DELETE supports i32, String and UUID extraction through `FromRowNamed::sqlite_dictionary_key` and its key-kind hook. Optional keys are unsupported even when populated. Manual hooks must be coherent; the ORM cannot establish semantic truthfulness. Qualified types and supported aliases follow derive contracts; arbitrary String aliases are not guaranteed to compile. INSERT-only exclusion does not prevent entity DELETE; relevant UPDATE predicate exclusion does.

Composite entity DELETE obtains all eligible explicit non-NULL key parts through `sqlite_update_values`, with exactly one matching bound value per key. Non-key entries returned by the hook are ignored when constructing the DELETE predicate, including duplicate non-key names and NULL non-key values; a key-only hook suffices. This does not mean non-key fields are never read or converted: the hook itself may read or convert them before returning its named values. Key values are matched by name using ASCII case-insensitive comparison and bound in metadata key order, regardless of hook entry order. Supported non-NULL SqlParam variants may be used. Neither form invokes instance validation or the legacy entity DELETE SQL builder.

Entity DELETE rejects keyless metadata, identity keys and keys excluded by `ignore_in_update`. For a simple key, the declared key kind and extracted value must agree; an unsupported kind, absent extraction or inconsistent value is an error, not a successful missing-row deletion. For composite keys, all metadata key names must be unique under ASCII case-insensitive comparison and every key must occur exactly once in the named hook with a non-NULL value. Missing, duplicate or NULL key parts are errors before DELETE execution. Non-key hook values are not used to build the predicate. These preconditions do not imply validation of arbitrary side effects in manual hooks. Both forms propagate DELETE execution failures and direct affected-row errors; neither guarantees rollback of a completed write.

For simple entity DELETE, supported derived key types are `i32`, `String` and `uuid::Uuid` (including supported spellings/aliases); `Option` keys are not supported. Manual extraction must return the corresponding `DictionaryKey::Int`, `String` or `Guid` with matching declared `DictionaryKeyKind`. Unsupported or incoherent extraction returns `SqliteDeleteError::MissingKeyValue`. For composite entity DELETE, the named hook may bind any non-NULL `SqlParam` variant; it is not limited to the three simple extraction types. Missing opt-in or composite hook returns `MappingNotEnabled`; invalid key metadata (including duplicate composite key names) returns `ExplicitKeyRequired`; missing, duplicate or NULL bound key parts return `MissingKeyValue`. These are variants of `SqliteDeleteError`, not new categories. See [implementation](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/infrastructure/generic_repository.rs#L92-L171).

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
| SQLite `insert_returning_id_async` | Separate returning-id validation category `SqliteInsertError::Validation`; not the ordinary typed rejection contract. Unsupported backend rejection is separate. |
| `SqliteTransactionRepository::insert_async` | Existing transaction-scoped validation behavior retains joined validator messages; earlier scoped operations may already have executed. Callback outcome and native transaction state govern rollback. |
| SQLite DELETE | No instance validation. |

Ordinary validation does not rule out arbitrary validator side effects. Direct or scoped validator messages must not be assumed safe to log.

### Public error catalogue

The following catalogue assigns **documentation IDs**, not runtime error codes, to every public RQuery-owned error variant in the reviewed source. Each ID has four decimal digits in TASS format: T = error type (classification below), A = functional area, SS = sequence 01–99 within that exact T/A pair. For example, 1101 reads 1 | 1 | 01. T is a documentary classification, not the Rust enum name or severity; A is a subsystem, never a database engine.

| T | Error type | Classification rule |
|---:|---|---|
| 1 | Validation and preconditions | Rejected validator, invalid input, metadata, configuration or operation eligibility, including unsupported operations and reentry/nesting. |
| 2 | Native operation and recovery failures | Native open/setup, prepare, execute, read, busy/constraint, begin, commit or rollback/cleanup failure. |
| 3 | Worker failures | Blocking permit acquisition or task failure. |
| 4 | Mapping and extraction failures | Row-mapping errors (including mapping metadata and read failures) and dictionary key extraction failure. |
| 5 | State and result violations | Unusable handle, inactive transaction, unfinished batch, duplicate decoded key or unexpected affected-row/result count. |

| A | Functional area | Scope |
|---:|---|---|
| 1 | Repository writes | Ordinary write validation, INSERT, returning-id, UPDATE and DELETE; shared INSERT errors retain this area in scoped INSERT. |
| 2 | Query construction and execution | Single and dual query building/execution. |
| 3 | Dictionary collection | Dictionary metadata, extraction and collection. |
| 4 | Connection lifecycle and shared handle | Open/configuration and unusable shared handle, including SqliteBatchError::Unusable. |
| 5 | Trusted batch execution | Batch transaction boundary and rollback. |
| 6 | Row mapping | Named/prefixed row conversion and optional entity mapping. |
| 7 | Transaction scope | Scoped reservation, begin/commit, worker and cleanup. |

Classification is assigned to the public variant, not each call site. In particular, mapping opt-in failures are preconditions (T=1), native query read failures are T=2, and SqliteMappingError::ReadFailure is T=4. A variant propagated through another subsystem keeps its original ID. Digits not listed in either legend are unassigned; 0 is not allocated. SS=00 is invalid. Once accepted, retain IDs permanently even when tables are reordered, variants are retired or implementation details change. Keep retired IDs reserved in the catalogue history; never reuse or renumber them. Allocate the next never-used sequence above the historical maximum within the same T/A pair. If 99 is exhausted, require an explicit catalogue design decision; do not wrap or silently change classification. The earlier flat 1–73 proposal was not accepted and is superseded, not a runtime compatibility migration.

These IDs are not enum discriminants, SQLite result or extended result codes, PostgreSQL SQLSTATE values, or SQL Server error numbers. No runtime lookup or API is introduced. Handle typed errors by Rust type and variant, not by matching Display text.

The shared API families below do not imply that every variant is reachable on every engine. Dictionary execution is SQLite-only. Most repository terminals return `anyhow::Result`; typed errors can be inspected by downcasting when present. `connect_sqlite` returns `Result<DatabaseRef, SqliteConnectionError>` directly; `SqliteRow::get` and `get_prefixed` return typed mapping results. Native driver errors, arbitrary application errors and untyped messages remain outside this numbered catalogue.

#### Shared validation

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1101 | `EntityValidationError::Rejected` | Ordinary repository INSERT/UPDATE on all three engines: validator returns Err, including an empty vector. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/infrastructure/generic_repository.rs#L15) |

#### Query construction (shared API)

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1201 | `QueryBuildError::NegativeLimit` | Query::try_to_sql for any dialect; DualQuery::try_to_sql for SQLite; checked SQLite execution paths. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L74) |
| 1202 | `QueryBuildError::UnsupportedJoin` | Checked SQLite query generation: RIGHT or FULL JOIN. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L74) |

#### Dual queries (shared API)

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1203 | `DualQueryError::MissingJoin` | Checked SQLite dual query without explicit join. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L83) |
| 1204 | `DualQueryError::OptionalRightRequiresLeftJoin` | Optional-right terminal without LEFT JOIN. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L83) |
| 1205 | `DualQueryError::OptionalRightUnsupported` | Optional-right terminal with non-SQLite dialect. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L83) |
| 1206 | `DualQueryError::BackendMismatch` | Dual execution with SQLite dialect/backend mismatch. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L83) |
| 1207 | `DualQueryError::MissingDatabase` | Dual execution without database reference. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L83) |

#### SQLite dictionary collection

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1301 | `DictionaryError::KeyCount` | Dictionary terminal requires exactly one metadata key. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L99) |
| 1302 | `DictionaryError::KeyType` | Declared key kind differs from requested terminal. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L99) |
| 4301 | `DictionaryError::KeyExtraction` | Mapped entity does not yield requested key variant. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L99) |
| 5301 | `DictionaryError::DuplicateKey` | Repeated decoded dictionary key. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/query.rs#L99) |

#### SQLite connection

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1401 | `SqliteConnectionError::EmptyPath` | Opening with empty path. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L15) |
| 2401 | `SqliteConnectionError::Open` | Native database open fails; retains rusqlite::Error. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L15) |
| 2402 | `SqliteConnectionError::Setup` | Busy timeout or foreign-key setup fails; retains rusqlite::Error. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L15) |
| 3401 | `SqliteConnectionError::WorkerUnavailable` | Opening cannot acquire blocking permit. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L15) |
| 3402 | `SqliteConnectionError::Worker` | Opening blocking task fails; retains JoinError. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L15) |

#### SQLite batch and shared handle

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 5501 | `SqliteBatchError::UnfinishedTransaction` | Successful batch leaves transaction active; rollback succeeds. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L29) |
| 2501 | `SqliteBatchError::Rollback` | Batch rollback fails; native handle discarded; retains rusqlite::Error. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L29) |
| 5401 | `SqliteBatchError::Unusable` | Operation requires native handle but connection is closed or discarded; also used by query/write/transaction paths. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L29) |

#### SQLite query execution

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1208 | `SqliteQueryError::MappingNotEnabled` | SQLite entity mapping not enabled, including default mapping hooks. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 1209 | `SqliteQueryError::NotReadOnly` | Prepared SELECT statement is not read-only. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 2201 | `SqliteQueryError::Prepare` | Query preparation fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 2202 | `SqliteQueryError::Execute` | Starting bound query fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 2203 | `SqliteQueryError::Read` | Row iteration or native column read fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 3201 | `SqliteQueryError::WorkerUnavailable` | Query blocking permit unavailable. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |
| 3202 | `SqliteQueryError::Worker` | Query blocking task fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L40) |

#### SQLite INSERT and returning-id

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1102 | `SqliteInsertError::MappingNotEnabled` | SQLite INSERT opt-in or named insert hook absent. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1103 | `SqliteInsertError::ExplicitKeyRequired` | Explicit INSERT has no key or an identity key; ordinary and scoped INSERT. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1104 | `SqliteInsertError::BackendUnsupported` | Returning-id called on non-SQLite backend, before validation. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1105 | `SqliteInsertError::GeneratedKeyRequired` | Returning-id key metadata, hook identity/ROWID alias or physical table/key eligibility check fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1106 | `SqliteInsertError::Validation` | Returning-id validator returns Err; not ordinary or scoped validation. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1107 | `SqliteInsertError::MissingKeyValue` | Explicit INSERT lacks a non-NULL bound key part. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 1108 | `SqliteInsertError::DuplicateColumn` | Duplicate ASCII-case-insensitive hook column or explicit key metadata name. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 2101 | `SqliteInsertError::Prepare` | INSERT preparation fails; ordinary explicit INSERT first classifies BUSY/CONSTRAINT; scoped and returning-id use stage error. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 2102 | `SqliteInsertError::Execute` | INSERT execution fails; ordinary explicit INSERT and returning-id statement query/row stepping first classify BUSY/CONSTRAINT. Returning-id i64 extraction retains this stage error; scoped INSERT execution retains Execute except native FOREIGNKEY, PRIMARYKEY and UNIQUE extended constraint codes. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 2103 | `SqliteInsertError::Busy` | Ordinary explicit INSERT prepare/execute and returning-id statement query/row stepping native primary BUSY, including extended BUSY; not LOCKED. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 2104 | `SqliteInsertError::ConstraintViolation` | Ordinary explicit INSERT prepare/execute and returning-id statement query/row stepping native primary CONSTRAINT, including extended codes; scoped INSERT statement execution only for native FOREIGNKEY, PRIMARYKEY and UNIQUE extended constraint codes. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 5101 | `SqliteInsertError::AffectedRows` | Explicit INSERT direct count differs from one; returning-id yields zero or multiple rows. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 3101 | `SqliteInsertError::WorkerUnavailable` | Ordinary explicit or returning-id INSERT blocking permit unavailable. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |
| 3102 | `SqliteInsertError::Worker` | Ordinary explicit or returning-id INSERT blocking task fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L61) |

#### SQLite UPDATE

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1109 | `SqliteUpdateError::MappingNotEnabled` | SQLite UPDATE opt-in or named update hook absent. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 1110 | `SqliteUpdateError::ExplicitKeyRequired` | No key, identity key or key excluded by ignore_in_update. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 1111 | `SqliteUpdateError::MissingKeyValue` | Metadata key missing or NULL in hook. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 1112 | `SqliteUpdateError::DuplicateColumn` | Duplicate ASCII-case-insensitive metadata key or hook column name. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 1113 | `SqliteUpdateError::NoUpdateColumns` | No writable non-key SET column. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 2105 | `SqliteUpdateError::Prepare` | UPDATE preparation fails; ordinary explicit-key terminal first classifies BUSY/CONSTRAINT. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 2106 | `SqliteUpdateError::Execute` | UPDATE execution fails; ordinary explicit-key terminal first classifies BUSY/CONSTRAINT. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 2109 | `SqliteUpdateError::Busy` | Ordinary explicit-key UPDATE prepare/execute native primary BUSY, including extended BUSY; not LOCKED. | [Source](../src/sqlite.rs) |
| 2110 | `SqliteUpdateError::ConstraintViolation` | Ordinary explicit-key UPDATE prepare/execute native primary CONSTRAINT, including extended codes. | [Source](../src/sqlite.rs) |
| 5102 | `SqliteUpdateError::AffectedRows` | More than one direct row affected; not a rollback guarantee. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 3103 | `SqliteUpdateError::WorkerUnavailable` | UPDATE blocking permit unavailable. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |
| 3104 | `SqliteUpdateError::Worker` | UPDATE blocking task fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L95) |

#### SQLite DELETE

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1114 | `SqliteDeleteError::MappingNotEnabled` | SQLite opt-in absent; composite entity DELETE also requires named update hook. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 1115 | `SqliteDeleteError::ExplicitKeyRequired` | Scalar/simple: not exactly one key or identity key; simple entity also rejects ignore_in_update. Composite entity: fewer than two keys, identity or ignore_in_update key, or duplicate ASCII-case-insensitive metadata key names. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 1116 | `SqliteDeleteError::MissingKeyValue` | Scalar NULL; simple entity absent/unsupported/mismatched kind or extraction; composite entity missing, duplicate or NULL named key value. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 2107 | `SqliteDeleteError::Prepare` | DELETE preparation fails; ordinary explicit-key terminal first classifies BUSY/CONSTRAINT. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 2108 | `SqliteDeleteError::Execute` | DELETE execution fails; ordinary explicit-key terminal first classifies BUSY/CONSTRAINT. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 2111 | `SqliteDeleteError::Busy` | Ordinary explicit-key DELETE prepare/execute native primary BUSY, including extended BUSY; not LOCKED. | [Source](../src/sqlite.rs) |
| 2112 | `SqliteDeleteError::ConstraintViolation` | Ordinary explicit-key DELETE prepare/execute native primary CONSTRAINT, including extended codes. | [Source](../src/sqlite.rs) |
| 5103 | `SqliteDeleteError::AffectedRows` | More than one direct row affected; not a rollback guarantee. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 3105 | `SqliteDeleteError::WorkerUnavailable` | DELETE blocking permit unavailable. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |
| 3106 | `SqliteDeleteError::Worker` | DELETE blocking task fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite.rs#L122) |

#### SQLite row mapping

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 4601 | `SqliteMappingError::MissingColumn` | Requested named/prefixed column absent. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4602 | `SqliteMappingError::UnexpectedNull` | Required non-optional value or matched entity key is NULL. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4603 | `SqliteMappingError::TypeMismatch` | Unexpected SQLite storage class. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4604 | `SqliteMappingError::InvalidValue` | Invalid representation or out-of-range value. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4605 | `SqliteMappingError::MissingEntityKey` | Optional entity mapping lacks key metadata. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4606 | `SqliteMappingError::PartialEntityKey` | Optional entity key is partially NULL. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |
| 4607 | `SqliteMappingError::ReadFailure` | Native or owned row column read fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite_mapping.rs#L8) |

#### SQLite transaction scope

| ID | Rust variant | Terminal / condition | Definition |
|---:|---|---|---|
| 1701 | `SqliteTransactionError::Reentrant` | Ordinary operation reenters reserved connection from callback task. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 1702 | `SqliteTransactionError::Nested` | Transaction callback attempts another transaction in same task. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 5701 | `SqliteTransactionError::Inactive` | Reservation absent or native transaction no longer active. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 2701 | `SqliteTransactionError::Begin` | BEGIN IMMEDIATE fails; carries optional native ErrorCode. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 2702 | `SqliteTransactionError::Commit` | COMMIT fails; carries optional native ErrorCode. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 3701 | `SqliteTransactionError::Worker` | Scoped blocking permit acquisition or task fails. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |
| 2703 | `SqliteTransactionError::Cleanup` | Rollback cleanup fails; connection discarded; optional native code and primary anyhow error as source. | [Source](https://github.com/LuigimonSoft/rquery-orm/blob/e1884147c5eaf5b8b1818f00fa66c384d844d68e/src/sqlite/transaction.rs#L22) |

PostgreSQL and SQL Server have no separate RQuery-owned engine error enum in this source. Their connection and execution paths propagate driver, transport, TLS or other errors through `anyhow`. Single-query missing database/backend mismatch and scalar lookup metadata rejection are untyped errors, not `DualQueryError` or a new lookup enum. Server dictionary terminals are unimplemented (panic), not typed errors. Direct validation returns `Vec<String>` on rejection; scoped INSERT validation joins messages into an untyped error. Batch SQL failures may propagate native errors; callback errors may propagate unchanged after successful rollback. No universal redaction guarantee is implied. Test-only prototypes, private implementation details, dependency error types, macro compile diagnostics and pending migration APIs receive no IDs.

Ordinary SQLite explicit-key INSERT distinguishes `SqliteInsertError::Busy` (native primary BUSY) and `SqliteInsertError::ConstraintViolation` (native primary CONSTRAINT, including extended constraint codes). These categories are redacted and do not retain the native error as source. LOCKED is not established as Busy by this contract. Ordinary SQLite explicit-key UPDATE and key/entity DELETE distinguish the same native primary categories in their respective typed error families, without retaining raw native diagnostics. Other prepare/execute failures retain their stage-specific error. LOCKED remains distinct from BUSY. Eligible ordinary SQLite generated-key returning-id INSERT uses the same existing INSERT categories for native failures from statement query and row stepping (including completion), with finite redacted messages and no retained native error. Eligibility checks, preparation and i64 extraction retain their existing stage errors; other execution failures retain Execute, including LOCKED. Generated-key callers that matched Execute for these BUSY/CONSTRAINT execution failures must now account for Busy/ConstraintViolation. Scoped explicit-key INSERT classifies only native statement execution FOREIGNKEY, PRIMARYKEY and UNIQUE extended constraint codes as ConstraintViolation, with the same finite redacted message and no retained native source. Preparation remains Prepare; other execution errors (including BUSY, LOCKED, CHECK, NOTNULL and trigger constraints) remain Execute. Deferred COMMIT and transaction cleanup remain separate. Scoped callers that matched Execute for those three native extended constraint codes must now account for ConstraintViolation. No automatic retry is added. Transaction reentry, nesting, inactive scope and cleanup failures are separate from ordinary INSERT classification. Mapping failures are not missing rows; affected-row failures are not rollback guarantees.

Redaction is not a universal guarantee for application logs or all database errors. The catalogue contains 77 distinct documentation IDs, including the four approved ordinary UPDATE/DELETE categories (2109–2112); the previous 73 IDs remain allocated. AC-008 remains partial: ordinary SQLite explicit-key write classification and invalid mapping are evidenced, but the returning-id extension is limited to eligible ordinary statement query/row stepping and is not covered by the historical evidence below. Scoped INSERT classification is limited to the three native execution constraints described above; its acceptance evidence is separate from the historical evidence below. Other scoped errors and native server-error compatibility remain separate, and all-terminal redaction and private source preservation are not established.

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

Postmerge [CI #386](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273) at `c65409b6408db087d392428cd067afc84a268da8`: 5/5 successful jobs, Sonar Quality Gate PASSED. This is the merged [PR #45](https://github.com/LuigimonSoft/rquery-orm/pull/45) baseline. No additional execution is claimed by this guide.

| Job | Result | Log |
|---|---|---|
| SQLite Linux | SUCCESS | [164457248149](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273/job/164457248149) |
| SQLite macOS | SUCCESS | [164457248398](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273/job/164457248398) |
| SQLite Windows | SUCCESS | [164457248428](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273/job/164457248428) |
| Servers | SUCCESS | [164457248460](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273/job/164457248460) |
| Sonar | SUCCESS | [164458263578](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53108599273/job/164458263578) |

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
| it_sqlite_update | 21 | 21 | 21 |
| it_sqlite_delete | 14 | 14 | 14 |
| it_sqlite_delete_entity | 20 | 20 | 20 |
| it_sqlite_insert_returning_id | 20 | 20 | 20 |
| unit_sqlite_create_table_prototype | 8 | 8 | 8 |

Zero failures in listed executions. Private transaction selector filters three tests per OS; not full library execution. The connection target includes the Unix-only `sqlite_file_prefix_is_literal` (`#[cfg(unix)]`), observed passing on Linux (log line 1150) and macOS (line 1050), not applicable on Windows. The other connection counts match the recorded platform results. Nine public transaction cases per OS are included in INSERT counts: commit/reopen, FK rollback, caught errors/implicit rollback, reentry/nesting, shared reservation, cancellation/unwind, commit failure/reuse, contention and busy timeout/reset. Do not double-count these 27 executions. Prototype counts do not establish public migration support.

ERR-01a evidence: all 21 UPDATE, 14 key DELETE and 20 entity DELETE target tests passed on each OS (165 target executions, including 24 executions of the eight directed ordinary error cases; do not add them again). The mapping target passed 5/5 on each OS, including `sqlite_rejects_invalid_values_and_redacts_payload` (Linux log line 1249, macOS 1145, Windows 1123). Ordinary INSERT retains the prior `sqlite_insert_explicit_key_distinguishes_busy_and_constraint` case. The general job passed 13 library tests, including both supplemental typed UPDATE/DELETE classification tests (lines 1242–1243; 28 internal checks, not 28 independent test results). No returning-id, scoped INSERT or server-native error-category expansion is implied. The reliability, security and maintainability ratings were 1, new-code coverage 96.0%, duplication 0.0%, and security hotspots reviewed 100.0%; all six quality conditions passed.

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

Later integrated evidence (PR #50 and PR #51): [CI #402](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53192245761) and [CI #405](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53200936752) succeeded on their respective integrated masters. PR #50 characterizes two ordinary local explicit-key INSERT cancellation phases, before reservation (no canceled write) and after native worker dispatch (write may complete), with settlement, recovery and reopen controls. PR #51 extends only native FK, primary-key and unique statement-execution constraint classification in scoped explicit-key INSERT; its [branch CI #403](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53196558652) passed public INSERT 34/34 and private transaction selector 12/12 (3 filtered) on each OS, and [PR CI #404](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53199150523) passed all five jobs including Sonar. These are later observations, not additions to the historical counts above. AC-006 and AC-008 remain partial; remote transactions, migrations, TLS and release acceptance are separate.

### Release-readiness limitations

[PR #43](https://github.com/LuigimonSoft/rquery-orm/pull/43) established the published-package compatibility baseline and version proposal; it did not approve release. Still pending: assembled documentation examples and doctests, an isolated package-consumer test with only declared dependencies, macro compatibility against the published ORM and the candidate pair, supported minimum Rust and bundled SQLite policy, a current approved dependency audit on the release graph, and an owner-approved coordinated version and distribution decision. Green CI is not an audit, a package-consumer acceptance result or a release authorization. Keep the current MIT terms. No version, dependency, lockfile, tag or publication change is proposed here.

## References and acceptance

Exact [baseline tree](https://github.com/LuigimonSoft/rquery-orm/tree/c65409b6408db087d392428cd067afc84a268da8). Compare [manifest](../Cargo.toml), [exports](../src/lib.rs), [connections](../src/db.rs), [repository](../src/repository.rs), [generic repository](../src/infrastructure/generic_repository.rs), [SQLite](../src/sqlite.rs), [transactions](../src/sqlite/transaction.rs), [mapping](../src/sqlite_mapping.rs), [query](../src/query.rs), [derive](../rquery-orm-macros/src/lib.rs), [tests](../tests/), [PostgreSQL](../tests/it_pg.rs), [SQL Server](../tests/it_mssql.rs), and [workflow](../.github/workflows/ci.yml).

This guide contributes to RF-012 and AC-009 inventory. It does not close either requirement, AC-008 or [issue #6](https://github.com/LuigimonSoft/rquery-orm/issues/6), authorize release or expand the ORM contract.
