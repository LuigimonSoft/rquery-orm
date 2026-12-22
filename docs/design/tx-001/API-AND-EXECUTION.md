# TX-001: Rust API candidate and executable validation assets

Status: design-only proposal for PR #35. No implementation, public API approval, CI edits, migration changes, or acceptance of RQ-AC-009. PRs #26 and #30 are out of scope.

## Proposed API

[api_candidate.rs](api_candidate.rs) gives the method shape and a caller example without depending on RQuery. Run `rustc --edition=2021 --crate-type=lib api_candidate.rs` from this directory. Trait names are sketch scaffolding, not proposed extension points. The candidate is an additive transaction method on a dedicated server adapter with typed connection settings and exclusive session ownership. It must not obtain the transaction client from the ordinary PostgreSQL `Arc<Client>` or SQL Server `Arc<Mutex<Client>>`. This deliberately limits the first increment to one mapped entity type per callback and sequential, explicit-key INSERTs. Multi-entity scopes, generated keys, CRUD expansion and raw SQL are not proposed here. Borrowed callback captures are allowed; a scope cannot be returned, cloned, or moved into a detached task. `R` and `E` are owned; callback errors are available as typed data, not in default public formatting. The compile check does not prove cancellation safety or any engine behavior.

Use the existing entity mapping and INSERT binding. Validate exactly once per eligible call before dispatch, reject generated/identity and ambiguous key metadata, preserve component order, and keep the first failure sticky. The callback's result alone never authorizes commit. The adapter retains exclusive physical-session ownership across cleanup; local transport closure is not proof of remote retirement. Baseline Cargo.lock: tokio-postgres 0.7.13 and tiberius 0.12.3. Preserve the existing public APIs and ordinary repositories.

## Executable native controls (isolated)

[native_controls.py](native_controls.py) uses Python 3.10+ and a native driver: psycopg 3 for PostgreSQL or pyodbc with an installed SQL Server ODBC driver for SQL Server. These are harness dependencies only; no change to RQuery's manifests. Use the existing MSSQL end-to-end job's disposable SQL Server setup as a template, not its existing database or production credentials. Create a fresh database for each invocation, use a dedicated test account limited to that database and normal certificate validation, and provide the DSN through the runner's private environment. No DSN is printed. The harness checks the database name on every connection and only creates new fixture tables; it does not create or drop databases. The operator or runner disposes of the database separately.

```sh
# Set TX001_DSN privately for the selected engine before running.
TX001_CONFIRM_DISPOSABLE=yes TX001_DATABASE=rquery_tx001_pg012345 python3 native_controls.py postgresql
# Use a different disposable database and change TX001_DSN for this step:
TX001_CONFIRM_DISPOSABLE=yes TX001_DATABASE=rquery_tx001_ms012345 python3 native_controls.py sqlserver
```

Checks: distinct live session IDs, exact committed rows, native duplicate-key classification, exact rollback rows, independent write during the transaction, and successful follow-up. PostgreSQL also checks that an independent READ COMMITTED observer does not see writes before commit. For SQL Server, the forthcoming ORM runner must either use documented row versioning and assert exact prior rows before finalization, or prove the observer's read entered an engine-observed wait before finalization, then assert exact rows after it resumes. A client timeout is not that proof. [PostgreSQL session functions](https://www.postgresql.org/docs/16/functions-info.html); [SQL Server session ID](https://learn.microsoft.com/en-us/sql/t-sql/functions/spid-transact-sql).

## Executable acceptance oracle for the future ORM runner

[check_orm_evidence.py](check_orm_evidence.py) compares real runner observations with [orm-oracle-0.3.json](orm-oracle-0.3.json) for one engine and exact candidate SHA. Invoke it once for each engine:

```sh
python3 check_orm_evidence.py evidence.json --engine postgresql --sha "$CANDIDATE_SHA"
# Run on the independently generated SQL Server report with --engine sqlserver.
```

Top-level report fields: `engine`, `sha`, `server_version`, `rust_driver_version`, `command_or_job`, integer `exit_code`, and `cases`. Each case is `{"evidence":"real-orm","observed":{...}}`. The runner emits observed values, not the golden JSON. The explicitly marked adapter-seam cases may instead report `adapter-seam`; both outcomes of lost COMMIT acknowledgement are required, and neither is a claim about real transport. A passing oracle checks structure and assertions, not provenance authenticity.

Use a fresh isolated fixture for each case, seeded with row (1, baseline), and an independent observer. For normal commit use keys 10 and 11. For native rollback insert key 20 then duplicate key 1; for caught validation use a valid first insert followed by an invalid mapped value and a third attempted insert after catching the error. For callback rollback and pre-handoff cancellation use a successful first write, when the gate allows it, and observe its absence after finalization. For the processed/lost COMMIT case insert (60, unknown-commit) before dispatch, and deliberately record whether the seam processed COMMIT; report unknown to the caller in both variants, without retries. The retirement control queries for disappearance of the identified session with a bounded observer, separately from local close, then commits key 40 using a fresh session. Do not infer it from connection drop or a timeout. For composite coverage use a dedicated fixture with ordered (key_a, key_b, label) and asymmetric key parts. Track validation and dispatch counts via test-only hooks. All expected cases, including cancellation barriers and fault outcomes, are versioned in the oracle.

Only the standalone controls and evidence verifier are executable in this proposal. The actual ORM test runner, engine runs, and eventual candidate CI are future work. Native controls, a passing synthetic report, or existing CI are not an ORM RED or GREEN.
