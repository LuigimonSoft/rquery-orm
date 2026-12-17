# SQLite acceptance contracts (#6)

PR #7 is infrastructure only. MSSQL and PostgreSQL run their existing Rust
tests; SonarQube enforces its quality gate. The SQLite fixture matrix runs
real SQLite through Python's standard library on Linux, macOS and Windows.
These smoke tests validate the fixture and runner environment, not the Rust ORM.

The Rust contracts below are intentionally staged specifications, not Cargo
targets, because the backend APIs are not available in this infrastructure PR.
They must be promoted to tests/ in the corresponding implementation PR.
They are not counted as passing tests. Their prior RED results and the
initial dialect implementation are preserved on feature/6-sqlite-dialect.

- Next PR: activate unit_sqlite_query.rs and implement/verify the dialect.
- Following PR: activate it_sqlite.rs with connection, mapping and basic CRUD.
- Subsequent PRs: cover the remaining acceptance cases.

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

- Require the SQLite fixture checks and all Rust contracts activated in each implementation PR to pass.
- Run cargo fmt --check, cargo clippy --all-targets, cargo test.
- Run actual PostgreSQL and MSSQL integration tests against isolated databases.
- Run SQLite on Linux, macOS and Windows.
- Record results and any unsupported capabilities in the PR.
- Owner review and approval through the PR; never merge directly into master.

