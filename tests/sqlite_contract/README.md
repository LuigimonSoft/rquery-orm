# SQLite acceptance contracts (#6)

PR #7 established infrastructure. This dialect milestone activates the Rust
SELECT generation contracts on Linux, macOS and Windows while retaining
the real SQLite fixture smoke checks. MSSQL and PostgreSQL regression tests
and SonarQube remain mandatory.

SQLite repository contracts remain staged until connection, mapping and CRUD
are implemented. They are not counted as passing tests.

Use Query::with_dialect(table, SqlDialect::Sqlite).try_to_sql() for checked
SELECT generation. Numbered parameters use ?1, ?2, etc. RIGHT/FULL JOIN
are deliberately unsupported in this initial milestone; use INNER/LEFT JOIN.
The legacy infallible to_sql API is unchecked. SQLite connection support is available; single-entity SQLite SELECT execution is available. DualQuery SELECT is supported; DML generation is future work.

The table name, column names and OrderBy strings are trusted SQL fragments;
only values passed as parameters are bound.

## Connection milestone

The new executable Rust target tests/it_sqlite_connection.rs is named
it_sqlite_connection in Cargo. It covers the backend kind, in-memory isolation,
file persistence, failed opens, default foreign key enforcement and bounded
busy waits. The CI runs it independently after the dialect contracts.
The API accepts paths (including ":memory:") and exposes an async
execute_batch on the SQLite handle for trusted SQL fixture/DDL only.
ORM mapping, CRUD, read-only/open-existing options, cancellation guarantees
and transaction APIs are separate milestones; no contract is waived.
The driver uses bundled rusqlite =0.32.1, an eight-job global blocking limit,
one serialized connection per handle and a two-second SQLite busy timeout.
Started batches may finish after caller cancellation. SQL batches are trusted input only.
Empty paths are rejected; SQLite URI interpretation is disabled. Open, setup
and worker errors are exposed through SqliteConnectionError. Unfinished
transactions are rolled back before reuse; a failed rollback discards the
connection. Use close().await for deterministic native resource release across
all shared references; repeated closes succeed, and operations on a closed
handle return SqliteBatchError::Unusable. Implicit last-handle destruction
is dispatched off the async executor, including when the handle outlives
the Tokio runtime. Implicit destruction is asynchronous; await close() when
file removal or immediate resource release is required.

Compatibility: adding Sqlite to the public DbKind and DatabaseRef enums
requires downstream exhaustive matches to add a Sqlite arm (or wildcard).
This breaking API change is recorded in the root [CHANGELOG.md](../../CHANGELOG.md)
under Unreleased. The compatibility baseline is the published ORM 1.0.0,
not the development manifest version. ORM 2.0.0 is proposed for owner review;
no release version, version bump or publication is approved here.

## Row mapping milestone

The executable it_sqlite_mapping target exercises actual SQLite rows using
the bundled driver, independently of ORM query execution. The
SqliteRow adapter exposes typed named and prefixed reads, preserving NULL
and rejecting invalid storage classes, overflow and malformed values.
Decimal, UUID and naive datetime use TEXT; integers and boolean use INTEGER
(boolean strictly 0 or 1), and bytes use BLOB. Decimal REAL conversion is
not accepted because it cannot preserve precision. Mapping errors must not
include raw cell values. Decimal parsing uses exact conversion (no rounding);
naive datetime accepts a space or T separator with optional fractional seconds.
Use a TEXT-affinity column for Decimal to avoid SQLite numeric coercion.
The adapter borrows the native row and cannot outlive the statement.

This first mapping step does not change the existing published Entity macro
dependency or require new methods on existing MSSQL/PostgreSQL mapping traits.
Derived entity mapping, optional joined entities, parameter binding and
repository execution remain follow-up contracts; the staged repository tests
are not counted as passing.

## Entity mapping milestone

The it_sqlite_entity target covers derived named/prefixed mapping, nullable
values, typed errors, and optional joined entities. Opt in with
#[table(name = "Employees", sqlite)] on an Entity derive. Existing server-only
entities do not require FromSqliteValue. The FromSqliteRow trait is separate
from legacy mapping traits; "t" becomes "t_".

SQLite ignored non-key fields are initialized with Default, not read from
the row. Relation fields are initialized with Default on all backends
(Option relations become None); loading related records is explicit. These
fields must implement Default. Existing legacy ignored-column reads are
unchanged. Key columns remain mapped. Optional joins check every key column:
all NULL means absent, partial NULL is an error, and missing keys or columns
are errors. Present entities still undergo strict mapping.

The checked-in macro source before SQLite is identical to the published
1.0.0 src/lib.rs, confirmed by the SHA-256 verified audit in CI run 49985458051.
The ORM pins the versioned local macro 1.1.0. Release tags must match the
committed ORM version, and the exact macro dependency must match its manifest.
The release workflow publishes the macro first without rewriting either
version. Actual release versions must be committed before tagging.
Single-entity SELECT execution is now implemented in the next milestone; CRUD remains outside this increment.

SonarQube depends on the regression and all SQLite matrix jobs; it runs only
when these pass, for internal PRs and master pushes. RED failures remain visible
and do not trigger analysis. The Quality Gate remains required for GREEN.

## Query execution milestone

The executable it_sqlite_query_execution target activates SELECT-only
functional contracts using GenericRepository and the existing query DSL:
joins, filters, order, limit, single/empty results, numbered parameter
binding for every SqlParam variant, SQL-looking text, and isolated handles.
Fixtures use trusted constant SQL via execute_batch rather than unimplemented
CRUD. The tests exercise real SQLite connections. Existing runtime API calls
failed RED with the unimplemented SQLite execution error in run 49995605819.
SELECT uses the existing serialized blocking worker and numbered bound values.
Native rows are copied into owned storage values (including raw TEXT bytes)
before mapping on the caller side, preserving legacy generic bounds. This
materializes the result set in memory. Opt-in Entity derives override a new
default FromRowNamed SQLite hook; server-only implementations remain valid.
SQLite execution requires the matching dialect and an attached database.
Only read-only statements are accepted; query driver errors are redacted.
Key lookup contracts, CRUD, transactions
and migration remain separate increments. Linux coverage includes this
target on GREEN; SonarQube is skipped if any matrix test fails.

### Single terminal and textual equality

For SQLite, to_single_async preserves Top(0) (returns None), rejects
Top(n) for n < 0 with QueryBuildError::NegativeLimit, and caps positive
or unspecified limits at one. SQL Server and PostgreSQL retain their
historical override to Top(1), including previously supplied limits.

Parameters retain SQLite storage classes. UUID, Decimal and NaiveDateTime
are bound as TEXT, using their Rust Display (to_string) representation.
For ordinary TEXT columns with BINARY collation, equality is textual, not
semantic: UUID uses lowercase hyphenated form, Decimal preserves scale
(e.g. 1.20 and 1.200 differ), and NaiveDateTime uses a space between date
and time and its Display fractional-second formatting. Store the matching
serialization when filtering with typed values. The decoder accepts
additional valid representations (such as uppercase UUID and T-separated
datetime), but decoding does not normalize stored data. Use an explicit
SqlParam::Text to match a known alternate spelling, or normalize existing
data before relying on typed equality. Column affinity and collation
remain SQLite semantics; no implicit numeric/date coercion is added.
TEXT affinity is required for exact Decimal storage.

Review contracts verify separate ON/WHERE parameters, native versus copied
row mapping (case-insensitive aliases and typed errors for missing columns,
NULL, wrong storage class and invalid UTF-8), and canonical versus alternate
text spellings. The initial review RED (run 49997950478) reproduced the
single-terminal zero-limit failure; the other nine execution tests passed.

## DualQuery milestone

Two isolated functional targets exercise real SQLite joins using the existing
GenericRepository<(T,U)> DSL. Required-side contracts preserve the current
Vec<(T,U)> terminal and verify t_/u_ aliases, colliding column names, nullable
fields, ON/WHERE parameter association, LIMIT, and typed missing/malformed
right-side errors. SQLite retains its INNER/LEFT-only baseline.

Additive SQLite-only API: to_list_optional_right_async() returns Vec<(T, Option<U>)>
for a left join; absence is determined by a constant projected from a nested right-side
join operand, independently of key values. Matched NULL keys are errors. A matched row with nullable fields is Some;
an invalid present row is a typed error. Composite/partial-key detection is
already covered by the entity mapping target. The legacy required-pair signature is unchanged. The optional terminal is isolated in its own target. RED run 50003709798
confirmed five runtime/dialect failures and the expected missing-method E0599. Both targets are mandatory on each OS; the optional step
runs even if the required target fails, and Sonar remains GREEN-only.
Review RED 50016743902 isolated qualified/aliased integer recognition.
Review coverage includes manual hooks, malformed keys, case-sensitive text,
limits before duplicates, six legacy panic contracts, and a real PostgreSQL
backend mismatch at Top(0) in it_pg.
DualQuery::new(PlaceholderStyle) retains legacy SQL; with_dialect and try_to_sql
provide explicit SQLite generation and validation. SQLite requires an explicit
INNER or LEFT JOIN, rejects negative limits, and binds ON before WHERE.
The required-pair terminal strictly maps both sides; absent mandatory values
are errors. The optional terminal requires LEFT JOIN, SQLite opt-in on both
entities and right-side key metadata (even for empty results). Unsupported
server use returns an error rather than changing legacy semantics. SQLite
projections omit ignored non-key fields, which the derive defaults. Both
terminals use the same bounded worker and owned-row adapter as single SELECT.
The marker uses an internal __rquery_presence alias reserved for this terminal.
It does not rely on rowid and supports views and WITHOUT ROWID tables.
For matched rows, all-NULL keys yield UnexpectedNull and partial keys yield
PartialEntityKey; the standalone key-only mapper retains its previous contract.
DualQueryError carries new validation variants; QueryBuildError and
SqliteQueryError retain their pre-PR variants. All validations apply with Top(0).
Self joins with table aliases are not introduced in this increment.
CRUD and key operations remain out of scope.

## Dictionary terminals milestone

The existing Query<T> terminals ToDictionaryKeyIntAsync,
ToDictionaryKeyGuidAsync and ToDictionaryKeyStringAsync now execute on SQLite only, preserving existing signatures and the
unimplemented server behavior; no new trait bounds are imposed.
The functional target it_sqlite_dictionary uses actual in-memory SQLite
and trusted fixture DDL/DML. It checks typed keys, filtered/limited results,
bound text, empty results, duplicate keys (including duplicate decoded UUIDs),
mapping failures, and negative limits. Semantics: reject duplicate
keys instead of overwriting, without exposing key values in errors; require
exactly one key of the terminal's requested Rust type, even for Top(0).
Reject composite keys rather than silently using their first component.
DictionaryError is additive; existing public enums are unchanged.
The derive emits default-compatible FromRowNamed hooks for key kind and
extraction from mapped entities, resolving the actual first-key Rust type
with TypeId and safe Any downcasts. This recognizes qualified types and
aliases independently of the legacy KeyAs* trait generation. The opt-in
derive additionally recognizes qualified std::string::String (and
alloc::string::String) for the generated server string decoder; arbitrary
String aliases may still fail to compile in that legacy decoder. No new
bounds are placed on Query or Entity.
Manual implementations may opt in to these hooks. Key count is checked before
extraction, so composite metadata is never reduced to its first component.
HashMap iteration order is unspecified. Dictionary key extraction
is not CRUD or key lookup. Those, transactions and releases remain separate.
RED run 50013230972 confirmed all nine tests failed at the unimplemented stub.
CI runs this target on all three OS; Linux includes it in existing LCOV and
Sonar remains GREEN-only.

## Explicit-key INSERT milestone

The existing Crud::insert_async(&entity) -> anyhow::Result<()> is the
only operation under test here. SQLite opt-in Record has one explicit
i32 key and ordinary text, i64, bool, datetime and nullable text fields.
The WITHOUT ROWID fixture requires the provided key, not an auto-generated
identity. Tests cover round-trip values (including apostrophe and Unicode),
file persistence after explicit close/reopen, and duplicate-key rejection
without overwriting the original row. Trusted constant SQL creates only
the fixture; all tested writes use the repository. Existing SELECT
terminals verify results; no key lookup API is introduced. The tests verify
value round trips, not the internal binding implementation by inspection.
RED run 50023983984 confirmed all three failures at the SQLite CRUD guard.
GREEN adds an opt-in Persistable values hook, quoted identifiers, numbered
binding and INSERT OR ABORT on the existing serialized worker. Exactly one
explicit non-identity key with a non-NULL value is required. Duplicate
conflicts are errors even under schema REPLACE or IGNORE policies, provided
physical PRIMARY KEY/UNIQUE enforces key uniqueness. Metadata alone does not
prevent duplicates. Triggers are outside the no-overwrite guarantee; direct
affected-row count excludes trigger side effects, so a count error does not
assert their absence. No dependencies,
server behavior, generated keys, update/delete, transactions or migrations
are changed. A dispatched write can finish after cancellation.
Review RED 50027363658 confirmed duplicate hook columns were accepted.
GREEN rejects ASCII case-insensitive duplicate names before SQL construction,
including repeated non-key names. Review contracts also cover manual missing/
NULL keys, validation, composite/ignored keys, default hooks, legacy SQL,
physical uniqueness, CHECK/NOT NULL/FK and RAISE(IGNORE), UUID/Decimal/BLOB,
quoted names and physical defaults for excluded columns.
Linux uses the existing instrumented test path and Sonar remains GREEN-only.

## Simple-key lookup milestone

The existing QueryExecutor::get_by_key_async(SqlParam) -> anyhow::Result<Option<T>>
is the only operation under test. Normal, constant in-memory fixtures use
explicit single i32 and String keys with physical primary-key constraints,
including apostrophe text and case-sensitive BINARY collation. A missing key
returns None; a matching key returns the exact mapped entity. Keyless and
composite metadata must be rejected, even if a supplied value matches no
row. The composite fixture deliberately shares the first key component
between two rows: this terminal must not treat the first component as a
complete key or return an arbitrary matching row. The tests do not prescribe
a new public error type or change SQLite affinity/collation semantics.

RED run 50034782166 confirmed four passing contracts and two runtime
failures in each of the three operating systems: the previous implementation
selected the first key component. GREEN validates exactly one metadata key
only for SQLite before building the query. The existing bound SELECT and
row mapping path is unchanged; SQLite affinity and collation still apply.
Physical uniqueness is a schema responsibility; without it LIMIT 1 returns
one unspecified match. NULL equality returns None. Names requiring SQL
quoting are outside the current SELECT/lookup scope (INSERT quoting is
independent). Tests cover Prepare, mapping errors, closed handles and missing
opt-in, absence despite malformed unrelated rows, UUID, affinity and NULL.
Independent server fixtures verify present/missing simple keys, keyless error
and composite first-component lookup on MSSQL and PostgreSQL.
CI #161 (50035692451) produced both LCOV reports, but the async_trait body
had no DA records for the new validation lines. A synchronous private helper
called by the terminal makes validation directly instrumentable; CI reports
its original LCOV line counts without editing reports or gate settings.
The server first-key path
and its keyless error are preserved. Fixture DDL/DML is setup only; no ORM
writes, new composite-key API, generated keys, transactions or migrations
are included.
Linux uses existing LCOV instrumentation and Sonar remains GREEN-only.

## Explicit-key UPDATE milestone

The existing Crud::update_async(&entity) -> anyhow::Result<()> is the only
write operation under test. A SQLite opt-in entity with one explicit i32
key updates the matching row's non-key fields, including ordinary apostrophe
text, i64, bool and nullable text. A second row must remain unchanged.
The fixture has a physical primary key and a BEFORE UPDATE OF Id trigger
that rejects even an assignment of the key to itself; the key belongs in
the predicate, not SET. Constant DDL/DML is fixture setup only.

Missing-row contract for this increment: zero matches is a successful
no-op, consistent with the existing server update path which discards the
affected-row count. No insert/upsert is implied. Updating identical values
also succeeds. The issue requires defining not-found semantics but does not
prescribe an error for zero matches. Existing API and legacy behavior remain
unchanged. No DELETE, composite-key API, transactions or migrations.

RED run 50045551806 confirmed all three runtime failures at the existing
SQLite CRUD guard. GREEN uses a default opt-in update values hook, private
statement builder and existing serialized blocking worker. The key is
separated from SET, names are quoted and values bound. Zero direct changes
is success, including missing rows; more than one is an error after execution
(not rollback). A physical unique key is a schema precondition; trigger
effects are outside direct-row guarantees. Review contracts demonstrate
both matching rows remain changed after AffectedRows on a nonunique key,
with the nonmatching sibling intact, and RAISE(IGNORE) returns success
without changing the fixture. No atomic rollback guarantee is introduced.
Manual hooks cover key position/case, duplicate and missing/NULL keys,
default hook, composite rejection and validation. Typed physical checks
cover UUID, Decimal TEXT, BLOB, DateTime, quoted names and NULL to Some.
REPLACE/IGNORE, NOT NULL and FK conflicts preserve the fixture and leave
the connection usable. PostgreSQL real UPDATE checks present/missing keys
and sibling isolation; manual legacy SQL/params are checked for both styles.
Additional contracts cover
unsupported metadata, empty SET, exclusions, prepare/constraint errors and
closed handles. No legacy builders, dependencies or CI gates change.
Linux uses existing LCOV instrumentation and Sonar remains GREEN-only.

## Explicit-key DELETE by key milestone

The existing Crud::delete_by_key_async(SqlParam) -> anyhow::Result<()> is
the only write operation under test. SQLite opt-in entities use one explicit
i32 or String key with a physical PRIMARY KEY. Normal constant in-memory
fixtures verify removal of only the selected row, complete preservation of
sibling rows, successful missing-key and repeated-delete no-ops, and exact
BINARY text equality with an apostrophe. Constant DDL/DML is setup only;
all tested deletions use the repository. The no-op contract follows the
existing server path which discards affected-row counts. No changes to
public signatures or MSSQL/PostgreSQL paths are made.

RED run 50056041019 confirmed all four runtime failures at the SQLite
CRUD guard on all three OSes. GREEN validates opt-in, single explicit
non-identity metadata and non-NULL parameter before building a quoted
DELETE with numbered binding on the existing serialized worker.
Additional contracts cover invalid metadata, NULL, Prepare, FK Execute,
closed handles and multiple direct matches without physical uniqueness.
Zero direct changes is success. More than one direct deletion returns
AffectedRows after execution; matching rows may already be deleted and
committed (no rollback guarantee). The nonunique fixture checks both
matching rows are gone and siblings remain intact. FK cascades and trigger
effects are outside direct-row counts. Review fixtures check two cascaded
children removed with unrelated parents/children intact, repeat deletion,
and RAISE(IGNORE) success with target retained. UUID canonical binding,
INTEGER affinity, quoted table/key with embedded quote use normal data;
physical constant SELECT checks the quoted fixture without extending SELECT.
Manual opt-in needs no persistence hooks or instance validation; exclusion
flags do not govern this terminal and delete-by-entity stays unsupported.
Real server fixtures independently verify simple present/missing/repeated
DELETE and historical first-component composite deletion, plus both legacy
placeholder builders. This is not composite SQLite support.
No new persistence hook, legacy
builder changes, delete-by-entity, composite/generated keys, transactions
or migrations. Linux uses existing LCOV instrumentation and Sonar remains
GREEN-only.

## Explicit-key DELETE by entity milestone

The existing Crud::delete_by_entity_async(&entity) -> anyhow::Result<()>
is the only new terminal under test. Scope is one explicit non-identity
key with physical PRIMARY KEY, using i32, String or UUID: these are already
extractable by the SQLite opt-in FromRowNamed dictionary key hook. The GREEN
implementation converts that existing typed key to SqlParam and reuses
the DELETE by key path, without new public API or server builder changes.
Other entity key types or manual implementations without extraction are
not promised by this increment; widening extraction needs a separate
contract decision. A key excluded from the legacy entity predicate is
not a supported fixture here. No instance validation or non-key predicate
is required by the existing entity DELETE terminal.

Normal in-memory fixtures check matching key even with stale non-key
fields, intact siblings, missing and repeated successful no-ops, BINARY
text with apostrophe, and canonical UUID. No new guarantees about
uniqueness, cascades, triggers or rollback beyond DELETE by key.
RED run 50067578248 confirmed five runtime failures at the SQLite CRUD
guard on all three OSes. GREEN shares metadata validation with DELETE
by key, rejects a key excluded by key ignore_in_update from the legacy
entity predicate, extracts i32/String/UUID through the existing hook,
and delegates directly to delete_by_key_async. Missing extraction (including
unsupported key type or manual default) returns MissingKeyValue. No
instance validation, legacy builder or new public API is introduced.
Additional rejection contracts preserve rows; the earlier excluded-key
fixture now expects ExplicitKeyRequired instead of the historical stub.
Review contracts require kind/variant coherence for manual extraction,
including missing kind; mismatch returns redacted MissingKeyValue before
execution. Manual valid extraction bypasses builders and validation.
Separate flags, i32/UUID aliases, qualified String, Option Some rejection,
FK/Prepare/closed/count and trigger parity, and noncanonical UUID TEXT
equality are covered. Real server fixtures verify entity deletion with
stale fields, missing/repeated keys, manual legacy implementations and
both composite components; both placeholder styles are checked. No
generated/composite SQLite keys, transactions or migrations. Linux uses
existing LCOV; Sonar GREEN-only.

## Generated integer key INSERT milestone

The existing Crud::insert_async(&entity) returns Result<()> and takes
an immutable entity reference; server paths discard the identity flag.
The authorized additive inherent GenericRepository::insert_returning_id_async
takes &T and returns Result<i64>, SQLite only. Crud and all existing
implementations stay intact.

Scope: one generated integer key, normal SQLite ROWID table with INTEGER
PRIMARY KEY, i64 entity key and i64 result. The input key is a placeholder
and must not be inserted or mutated. Constant in-memory fixtures seed a
row above i32 range; two successive generated IDs must identify their
actual persisted rows, preserving the seed and bound non-key values.
UNIQUE and CHECK failures must return the existing redacted Execute
error, not an earlier ID, leave existing rows intact, and permit a
subsequent valid insert. Existing explicit-key INSERT remains successful
and the original terminal continues to reject identity metadata.
RED run 50083937771 confirmed two failures and one passing regression
on each OS. GREEN uses existing INSERT hook, omits generated key,
validates physical INTEGER PRIMARY KEY rowid alias (ordinary main/temp
table), quotes identifiers and binds values in INSERT OR ABORT RETURNING.
The worker consumes the statement through completion before returning
the i64; no last identity fallback. Additional fixtures verify DEFAULT
VALUES, explicit metadata rejection, WITHOUT ROWID/PRIMARY KEY DESC/INT
schema rejection and trigger IGNORE without stale ID. Entity validation
and errors are redacted. AFTER trigger changes to the inserted key/row
are outside the direct RETURNING guarantee; dispatched cancellation may
complete. No composite keys, transactions, migrations or publication.
Review RED 50088848052 confirmed four failures for supplied rowid aliases
(including NULL) with eight passing contracts on each OS. GREEN rejects
effective aliases using physical column metadata under the same worker
before preparing INSERT; real shadowing columns remain writable.
Review fixtures cover schema resolution, manual errors, concurrent clones,
file reopen, AFTER triggers, FK and conflict policies and server rejection
plus legacy explicit INSERT. Attached schemas are unsupported.
Linux uses existing LCOV; Sonar GREEN-only.

## Explicit composite-key INSERT milestone

RQ-RF-007 / INSERT portion of RQ-AC-004. Existing Crud::insert_async(&T)
returns Result<()>; the SQLite INSERT hook already emits all non-excluded
explicit key values. Before this milestone the repository rejected multiple KeyMeta entries.
No public signature or server path needs changing for this increment.
Two synthetic contracts use a physical PRIMARY KEY (PartA, PartB),
both NOT NULL, WITHOUT ROWID: rows sharing PartA but distinct PartB must
coexist, and a full-key duplicate must return the existing redacted
Execute error without overwriting any row, followed by successful recovery.
The duplicate fixture is seeded by constant SQL to reach the duplicate
operation in RED; the coexistence test uses repository writes exclusively.
Existing blanket composite rejection assertion is superseded by the
new positive contract; ignored-key rejection remains intact.
RED run 50105250960 confirmed two runtime failures at ExplicitKeyRequired
and fourteen passing tests per OS. GREEN validates nonempty explicit key
metadata, rejects identity/excluded parts and duplicate key names, checks
every part has a non-NULL bound value, and reuses the same quoted INSERT
OR ABORT and worker. Manual hook tests cover missing/NULL first and second
parts, duplicate names and case-insensitive valid binding. Metadata tests
reject identity and excluded parts. The existing error variants remain;
ExplicitKeyRequired display text now describes the expanded contract.
Physical complete-key uniqueness remains the schema's responsibility.
Existing simple-key INSERT
contracts and generated-key tests remain unchanged apart from removing
the obsolete rejection assertion. Existing CI target and coverage remain
unchanged. Composite lookup/update/delete, generated composite keys,
transactions, migrations and releases are out of scope.
Review coverage (no reproduced regression, no artificial RED): duplicate
KeyMeta names exact/ASCII case variants, identity/exclusion in either
position, absent hook/no opt-in and preserved validation semantics; full
PK/UNIQUE conflicts under REPLACE/IGNORE, and repeated keys without a
physical unique constraint. Three-part manual fixture uses quoted names,
canonical UUID TEXT and reordered binding with an interleaved non-key
column; missing/NULL third part and full duplicate are rejected. Same
fixture family confirmed adjacent key terminals rejected composite
metadata at the INSERT milestone; UPDATE is now covered by its own increment. Actual server tests assert both complete key parameters and
legacy Result<()> with sibling rows preserved. No production changes.

## Explicit composite-key UPDATE milestone

RQ-RF-007 / UPDATE portion of RQ-AC-004. Existing Crud::update_async(&T)
returns Result<()> and the existing SQLite update hook emits eligible
explicit key parts and writable non-key values. The historical helper
rejects multiple KeyMeta entries; no new public signature is needed.
One functional contract uses a physical two-part PRIMARY KEY WITHOUT ROWID,
two rows sharing PartA, a text key containing an apostrophe, and a BEFORE
UPDATE OF trigger guarding both key columns. Only the full-key match may
change its non-key label. Missing full key remains successful no-op and
repeated identical update remains successful. Read-back uses SELECT list,
not composite lookup. RED run 50117989005 confirmed ExplicitKeyRequired
on the first update and twelve passing tests on each OS. GREEN validates
all explicit key parts (nonempty unique metadata, non-NULL values),
separates all keys from SET, and builds an AND predicate in metadata order
with SET parameters first. The strengthened fixture adds a third row
sharing only PartB, verifies both siblings and both missing-key directions,
and retains the trigger guarding both key columns. Additional manual
contracts exercise reversed hook order, case-insensitive binding,
missing/NULL parts, duplicate columns and empty SET; ambiguous metadata,
identity and excluded key parts are rejected before hook execution.
ExplicitKeyRequired Display changes, not its enum variant or signature.
Physical complete-key uniqueness and existing worker count semantics remain
unchanged. Obsolete blanket composite UPDATE rejection assertions in UPDATE
and INSERT suites are superseded only for UPDATE; other terminal guards
remain tested. No production, worker, server, API, CI or count semantics
changes in RED. No lookup/DELETE, transaction, migration or release.

Review coverage (no observed regression, no artificial RED): three-part
manual UPDATE with two SET values, quoted names, reordered hook, all
three single-component-different siblings, guarded keys, missing/NULL
third part and missing full key. Nonunique full-key matches demonstrate
AffectedRows after both writes, while partial-key siblings remain intact.
REPLACE/IGNORE and trigger suppression preserve direct count semantics;
recovery is tested. Metadata/hook rejection and derive exclusions are
expanded. INSERT and UPDATE coexist while lookup/DELETE/generated-key
terminals retain composite rejection. Real PostgreSQL/MSSQL UPDATE
fixtures verify legacy SQL, parameter order, Result<()>, missing/repeated
updates and both siblings. No production or CI changes.

## Explicit composite-key DELETE by entity milestone

RQ-RF-007 / DELETE portion of RQ-AC-004. The existing
Crud::delete_by_entity_async(&T) -> Result<()> receives the complete entity.
The existing sqlite_update_values hook already supplies all eligible explicit
key parts by name; the SQLite-only composite branch extracts only
those parts, without calling legacy SQL builders or introducing a public
hook. Single-key DELETE continues to use its dictionary extraction contract.
The historical helper rejected multiple KeyMeta entries before extraction.
One functional fixture with a physical two-part primary key and three rows
checks that only the full-key target is deleted, despite stale non-key input.
Each remaining row shares a different key part with the target. Repeated
DELETE and missing full keys sharing either part remain successful no-ops.
Read-back uses SELECT list. RED run 50135770695 confirmed ExplicitKeyRequired
on first delete_by_entity_async call, with twelve passing tests per OS.
GREEN uses a private composite-only helper, validates unique eligible
metadata and exactly one non-NULL named value per key part, ignores all
non-key entries, and binds an AND predicate in metadata order. Manual
contracts cover reordered mixed-case names, missing/NULL/duplicate parts,
absent hook, non-opt-in, identity/excluded/ambiguous metadata and unchanged
rows on rejection. No validation or server builder is called. Existing
simple-key extraction, scalar guards, error Display and worker unchanged. Obsolete blanket entity composite DELETE
rejection assertions in INSERT, UPDATE and entity DELETE suites are removed;
scalar DELETE and lookup guards remain. No production, API, server, worker,
CI or count changes in RED. No scalar composite API or release.

Review coverage: three-part manual i32/UUID/i64 predicate with quoted
identifiers (including embedded quotes), reordered key-only hook and all
three partial-key siblings, missing/NULL/duplicate third part and no-op.
Nonunique full-key matches return AffectedRows after both deletions;
restrictive FK, trigger IGNORE, Prepare and Unusable retain worker
semantics. Duplicate non-key entries are ignored by DELETE, unlike UPDATE.
The full hook can read non-key fields; no claim is made that extraction
never accesses them. Manual value truthfulness is not verified. Exact
duplicate metadata and derive key/non-key exclusions are covered. Existing
real server fixture already had both partial-key siblings; both missing
directions now verify unchanged rows before deletion. Integrated SQLite
INSERT/UPDATE/entity DELETE preserves scalar lookup/DELETE/generated-ID
rejections before and after. No production behavior or CI changes.

## Composite-key lookup through the existing SQLite query builder

RQ-RF-007 / lookup portion of RQ-AC-004. Owner decision: use the existing
SELECT DSL, not a new composite-key terminal. A synthetic physical
composite primary key fixture with i32/text parts, bound apostrophe and
two different partial-key siblings checks exact SQL and parameter order,
all three exact matches (list cardinality and single result), missing
full keys sharing either part and binary case mismatch. Scalar lookup
still rejects composite metadata and all fixture rows remain intact.
The caller must supply all key parts joined by AND; physical uniqueness
is the schema's responsibility. No new API, production or server changes;
coverage of existing behavior, not an artificial RED.

## Acceptance matrix

| Contract | Required executable coverage |
| --- | --- |
| AC-001 | file reopen, isolated in-memory handles, open-existing/read-only failure |
| AC-002 | typed filters, join, order, limits, bound apostrophe/SQL payload |
| AC-003 | all supported types, exact Decimal, NULL, aliases, outer joins, bad conversion |
| AC-004 | explicit/generated keys, full composite get/update/delete, unaffected sibling |
| AC-005 | commit, CHECK/FK failure, rollback and no orphan records |
| AC-006 | independent writes, bounded contention, cancellation and truthful commit outcome |
| AC-007 | repeat migration, atomic failure, reject newer schema |
| AC-008 | typed duplicate/FK/mapping errors, sensitive values absent from logs |
| AC-009 | real SQLite, MSSQL and PostgreSQL CRUD/filter/key/transaction runs |
| AC-010 | reject invalid TLS cert/hostname, no downgrade; explicit local override |

Proposed APIs in the draft: SqlDialect::Sqlite, Query::with_dialect,
try_to_sql(), connect_sqlite(path), and an async execute_batch method on the
SQLite handle. These are design proposals, not approved API changes.
Transactions, migration, mapping, and composite key API decisions
remain open. No ignored tests or false success assertions should substitute
for real acceptance coverage.

## Merge gate

- Require the SQLite fixture checks and all Rust contracts activated in each implementation PR to pass.
- Run cargo fmt --check, cargo clippy --all-targets, cargo test.
- Run actual PostgreSQL and MSSQL integration tests against isolated databases.
- Run SQLite on Linux, macOS and Windows.
- Record results and any unsupported capabilities in the PR.
- Owner review and approval through the PR; never merge directly into master.

