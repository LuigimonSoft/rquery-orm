# Changelog

## Unreleased

Development source only; no published release is implied.

### Breaking changes

- Ordinary `GenericRepository::insert_async` and `update_async` return redacted `EntityValidationError::Rejected` on all three backends. Downcast instead of matching validator messages. Direct `Validatable::validate()` and native errors are unchanged. Other terminals retain their own contracts.
- `DbKind` and `DatabaseRef` include `Sqlite`; exhaustive matches must handle it or use a wildcard. The published ORM 1.0.0 is the compatibility baseline (development manifest 0.1.0). A 2.0.0 ORM release is proposed for owner review because this breaks exhaustive matches. No release version, version bump or publication is approved here.

### Added

- Opt-in `not_blank` for recognized string fields, with optional `error_not_blank` custom message. Rejects present Unicode-trimmed blank values without mutation; `None` follows existing presence rules. Existing validation behavior is retained.
- Opt-in signed integer bounds (`greater_than`, `greater_than_or_equal`, `less_than`, `less_than_or_equal`) with corresponding custom error messages for direct `i32`, `i64` and supported `Option` fields. Compile-time checks reject invalid, conflicting or unrepresentable bounds; existing presence rules and repository error contracts are unchanged.
- Opt-in `one_of` literal string membership with optional `error_one_of` for direct `String` and `Option<String>` fields. Exact comparisons, existing presence rules and validation order are preserved; membership runs after `not_blank`.
- Opt-in `starts_with`, `ends_with` and `contains` for direct `String` and `Option<String>` fields, with optional corresponding `error_` messages. Exact literal checks follow membership in prefix, suffix, substring order; existing presence and nonmutation semantics remain.
- Opt-in `required_when` on direct strings and optional strings using another direct Boolean field of the same struct, with optional `error_required_when`. Unconditional required takes precedence; true triggers reject absent/empty values, false preserves legacy checks.
- Opt-in named synchronous `custom` callbacks for direct String, i32, i64, bool and their direct Option forms, with optional `error_custom`. Present values are borrowed and checked once after existing field checks; None never invokes the callback. Compatible safe function-pointer typing does not prove purity.
- Opt-in six same-struct field comparisons (`greater_than_field`, `greater_than_or_equal_field`, `less_than_field`, `less_than_or_equal_field`, `equal_to_field`, `not_equal_to_field`). Ordered direct i32/i64 and equality/inequality also direct String/bool, with corresponding direct Option forms; compare only both present and same inner type. Existing presence checks remain independent; fixed comparison order follows built-in validation and precedes custom. Optional literal error overrides, no casts or new database behavior.
- Initial typed directional ordering on single-entity `Query<T>`: `OrderByAsc`, `OrderByDesc`, `ThenByAsc`, `ThenByDesc`, typed `OrderColumns` accessors and `order_columns!` groups. Existing raw ordering and string constants remain unchanged and are not deprecated; typed join/alias/dual-query, NULL-ordering and collation equivalence are outside this scope.
- Initial direct same-entity typed DTO projection with `#[derive(Projection)]`, `Query::Select::<P>()`, checked SQL, owned list and single-row terminals. Supports direct i32/i64/bool/String and Option forms with exact semantic source types and optional source renaming; validates aliases and detects incompatible native reads and required NULL; DTO-specific SQL Server conversion is not blanket metadata equivalence for differently typed NULL. Existing entity terminals are unchanged; joins, aliases, raw order, arbitrary expressions, grouping and other types are outside this subset.
- Additive `CountAsync` (i64) and `AnyAsync` (bool) on canonical single-table Query<T>, native COUNT_BIG on SQL Server, COUNT on PostgreSQL/SQLite, and EXISTS. Positive Top caps Count; zero cap validates configured backend and SQLite opt-in before returning without I/O. Strict one non-null native scalar, no entity materialization. Joins/raw order and broader aggregates are outside scope.
- Checked SQLite SELECT dialect and numbered bound parameters.
- Async SQLite file and isolated memory connections, typed errors, foreign keys enabled initially, bounded lock contention, explicit close and shared-handle invalidation.
- Opt-in SQLite named and prefixed entity mapping, including optional joined entities; per-type metadata. Matching local macro 1.1.0 is required; publish the macro before the ORM release.
- Strict scalar mapping, exact Decimal, nullable values and redacted conversion errors.
- SQLite connection and dialect contracts on Linux, macOS and Windows.
- Single-entity SELECT execution and binding of SqlParam variants.
- DualQuery with prefixed mapping and additive optional-right LEFT JOIN, preserving required-pair and legacy SQL APIs.
- Dictionary terminals for eligible i32, UUID and String single keys, with duplicate rejection.
- Explicit-key INSERT with bound values, direct-row checks and typed errors.
- Simple-key lookup, rejecting keyless and composite metadata while preserving server behavior.
- Explicit-key UPDATE with bound non-key assignments and missing-row no-op.
- Explicit-key DELETE by key with bound values and missing-row no-op.
- DELETE by entity for eligible i32, String and UUID keys.
- SQLite-only `insert_returning_id_async` returning the direct inserted i64 key.
- Composite explicit-key INSERT, UPDATE and entity DELETE, using all key parts; UPDATE excludes keys from SET.
- Composite lookup through SELECT with all key predicates supplied by the caller; no new scalar terminal.
- Async SQLite transaction callbacks with lifetime-bound scoped INSERT repository, connection reservation and cleanup; successful callbacks request commit, failed callbacks request rollback.
- Transaction regression coverage for commit, rollback, reservation, cancellation, recovery and contention.
- Per-connection busy timeout coverage, including default restoration on reopen.
- Ordinary explicit-key SQLite INSERT distinguishes busy and constraint errors without establishing equivalent classification for other terminals.

- Ordinary SQLite explicit-key INSERT exposes `SqliteInsertError::Busy` and `SqliteInsertError::ConstraintViolation`; this classification does not extend to other terminals.
- The matching macro is built from checked-in source at exact version 1.1.0 and must be published before a future ORM release.

### Documentation

- Canonical English README and equivalent Spanish, French and Simplified Chinese README translations, organized by backend with shared instructions last.
- Consolidated [SQLite guide](docs/sqlite.md), including historical evidence and later scoped-write/cancellation coverage. Four synchronized validation guides with source-backed examples, including the initial conditional, synchronous custom and cross-property validators; standalone consumer compilation remains unverified.

- Synchronized English, Spanish, French and Simplified Chinese typed-ordering examples. Post-merge CI #435 verified 45 exact returned-ID sequence assertions across five local engine/OS runs on a five-row non-NULL integer fixture; not independent standalone consumer compilation or proof of date, string-collation or NULL ordering.

- Synchronized four-language DTO and Count/Any documentation and three shared source-backed examples. Integrated [PR CI #446](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53341793483) passed 5/5 jobs including Sonar, dedicated Linux 14 DTO behavior and 22 compile fixtures, existing local native scalar/Count/Any checks and SQLite regressions on three OS. This does not establish standalone consumer compilation, DTO-specific cross-platform or broader backend parity.

### Limitations

- SQLite scalar composite lookup and DELETE are rejected. Server first-key behavior remains historical, not complete composite-key support.
- Ordinary SQLite INSERT and UPDATE require explicit non-identity keys. Generated integer-key INSERT is a separate terminal with physical schema requirements.
- Other generated-key forms and unsupported simple-key entity DELETE types remain outside the contract.
- Transaction-scoped SQLite repository exposes INSERT only; no scoped SELECT, UPDATE, DELETE, returning-id, nested transactions or savepoints.
- Cancellation after dispatch does not guarantee rollback. Busy timeout is not a whole-operation deadline; no automatic write retry is introduced.
- SQLite-specific dictionary, optional-right, returning-id and transaction APIs do not establish equivalent server APIs.
- No public versioned SQLite migration API is available. CREATE TABLE prototype coverage is not migration acceptance.
- Existing regression success does not establish complete issue #6 acceptance.
