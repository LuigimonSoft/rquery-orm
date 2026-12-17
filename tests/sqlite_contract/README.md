# SQLite acceptance contracts (#6)

MSSQL is the reference for public CRUD and query behavior; SQLite-specific
requirements in #6 take precedence where engine behavior differs.
This is a test-first draft, not a working SQLite backend.

The Rust contracts in this directory are deliberately not Cargo integration
targets yet: their proposed connection/dialect APIs do not exist. Move them
to tests/ when those APIs are introduced, without weakening assertions.
Do not approve or merge based on existing tests alone.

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
Driver, transactions, migration, mapping, and composite key API decisions
remain open. No ignored tests or false success assertions should substitute
for real acceptance coverage.

## Merge gate

- Enable the SQLite Rust contracts as regular Cargo integration targets.
- Run cargo fmt --check, cargo clippy --all-targets, cargo test.
- Run actual PostgreSQL and MSSQL integration tests against isolated databases.
- Run SQLite on Linux, macOS and Windows.
- Record results and any unsupported capabilities in the PR.
- Owner review and approval through the PR; never merge directly into master.
