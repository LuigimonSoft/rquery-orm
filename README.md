# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Contents

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Shared usage](#shared-usage)
- [Validation rules and examples](#validation-rules)
- [How to contribute](#contributing)

Lightweight Rust ORM with a SQL-style query builder, entity derivation, row mapping and asynchronous repositories. This guide describes Unreleased development source, not a published package. Backend semantics differ.

## SQLite

### Connection

```rust
use rquery_orm::{connect_sqlite, DatabaseRef};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let DatabaseRef::Sqlite(connection) =
        connect_sqlite("app.sqlite").await?
    else {
        unreachable!("connect_sqlite returns the SQLite backend");
    };
    connection.close().await?;
    Ok(())
}
```

Independent `":memory:"` connections have separate databases; shared handles refer to the same connection. Explicit asynchronous close invalidates shared handles. The initial busy timeout is 2,000 ms per connection, not an operation deadline. A dispatched operation may finish after cancellation.

### Entities

```rust
use rquery_orm::Entity;

#[derive(Entity, Debug, Clone)]
#[table(name = "Employees", sqlite)]
struct Employee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    name: String,
}
```

SQLite mapping is opt-in. Named and prefixed mapping are supported; ignored non-key fields and relation fields use `Default`, not automatic relation loading.

### Capabilities and limits

SQLite supports SELECT, bound filters, INNER/LEFT JOIN, optional-right LEFT JOIN, eligible single-key dictionaries, explicit-key INSERT/UPDATE, simple lookup and DELETE, and eligible composite entity DELETE. Composite lookup requires all key predicates in the DSL. Scalar composite lookup and DELETE are rejected. Generated integer-key INSERT uses a separate terminal. The transaction callback exposes scoped INSERT only, not full CRUD. No public versioned migration API is available; CREATE TABLE prototype tests do not establish migration support. See the [SQLite guide](docs/sqlite.md) (English).

## PostgreSQL

### Connection

```rust
use rquery_orm::connect_postgres;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let db = connect_postgres(
        "localhost", 5432, "mydb", "postgres", "secret",
    ).await?;
    Ok(())
}
```

Illustrative local credentials only. PostgreSQL uses positional placeholders and existing server repository APIs. See [integration tests](tests/it_pg.rs).

## SQL Server

### Connection

Use `connect_mssql`; see [connection implementation](src/db.rs) and [integration tests](tests/it_mssql.rs) for the signature and executable examples. SQL Server uses its own parameter placeholders. Connection examples are not production TLS guidance.

## Shared usage

### Installation

```toml
[dependencies]
rquery-orm = { path = "../rquery-orm" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
anyhow = "1"
chrono = { version = "0.4", features = ["clock"] }
regex = "1"
tiberius = { version = "0.12.3", default-features = false, features = ["native-tls", "tds73", "chrono", "rust_decimal"] }
tokio-postgres = { version = "0.7", features = ["with-uuid-1", "with-chrono-0_4", "with-serde_json-1"] }
```

Adjust the local path. The development manifest declares ORM 0.1.0 and local macro 1.1.0. All three drivers are included; there are no independent backend-selection Cargo features. SQLite uses bundled rusqlite 0.32.1. Matching published versions are not evidence of Unreleased availability. Exhaustive matches on `DbKind` and `DatabaseRef` must handle `Sqlite` or a wildcard.

For reproducible development, use the exact baseline checkout and retain the ORM Cargo.lock; consumer applications must retain their own lockfile. The matching macro is built from checked-in source and must precede any future ORM publication. The published ORM 1.0.0 is the compatibility baseline, not the development manifest version. The new enum variants are a breaking change for exhaustive matches; a 2.0.0 ORM release is proposed for owner review, not approved or announced.

### Declaring an entity

```rust
use chrono::NaiveDateTime;
use rquery_orm::Entity;

#[derive(Entity, Debug, Clone)]
#[table(name = "Employees")]
pub struct Employees {
    #[key(is_identity = true)]
    pub employee_id: i32,
    #[column]
    pub first_name: String,
    #[column]
    pub last_name: String,
    #[column]
    pub age: i32,
    #[column]
    pub hire_date: NaiveDateTime,
}
```

Historical server-oriented identity example. Ordinary SQLite INSERT requires explicit non-identity keys. The following historical fragments assume application-defined entities and fields, including Countries and country_id; they are not one standalone application.

### Building queries

```rust
use rquery_orm::{col, on, condition, GenericRepository, JoinType, QueryExecutor};
let repo = GenericRepository::<Employees>::new(db);
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == "Mex"))
    .OrderBy("Employees.HireDate DESC")
    .Top(10).to_list_async().await?;
```

### Join

```rust
use rquery_orm::{on, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .to_list_async().await?;
```

```rust
use rquery_orm::{col, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, "Countries C", col!("Employees.CountryId").eq(col!("C.CountryId")))
    .to_list_async().await?;
```

### Where

```rust
use rquery_orm::condition;
let rows = repo.Select().Where(condition!(Employees::country_id == "Mex"))
    .to_list_async().await?;
```

```rust
use rquery_orm::{on, condition, JoinType};
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == Countries::country_id))
    .to_list_async().await?;
```

```rust
use rquery_orm::condition;
let rows = repo.Select().Where(condition!("E.CountryId" == "Mex"))
    .to_list_async().await?;
```

The last fragment assumes alias E is established. Bind untrusted values; identifiers, aliases and OrderBy fragments must be trusted. Dialect restrictions apply. SQLite preserves Top(0) for single results; servers historically override it with Top(1).

### Insert

```rust
use rquery_orm::Crud;
let employee = Employees {
    employee_id: 0,
    first_name: "Ann".into(),
    last_name: "Lee".into(),
    age: 30,
    hire_date: chrono::Utc::now().naive_utc(),
};
repo.insert_async(&employee).await?;
```

This identity example is server-oriented. SQLite generated integer keys require `insert_returning_id_async` and its physical schema preconditions.

### Update

```rust
let mut e = rows[0].clone();
e.last_name = "Updated".into();
repo.update_async(&e).await?;
```

Assumes a nonempty result.

### Delete

```rust
use rquery_orm::val;
repo.delete_by_key_async(val!(e.employee_id)).await?;
```

Use scalar terminals for appropriate simple keys only. PostgreSQL and SQL Server retain historical first-key scalar lookup and DELETE for composite metadata; this is not complete composite-key behavior. Use complete predicates for composite lookup. Physical uniqueness is required; affected-row errors after writes do not guarantee rollback. Triggers may affect additional rows.

<a name="validation-rules"></a>

### Validations

These independent examples demonstrate direct validation without a database. Use the local development checkout; they are source-backed examples, not independently compiled consumer programs. Macro-generated code refers to `tiberius::Row`, `tokio_postgres::Row` and, when using regex, `regex::Regex`; declare the compatible direct dependencies described in the [SQLite guide](docs/sqlite.md#status-and-installation) and `regex = "1"` for the regex example.

#### Presence, length and regex

`required` rejects empty strings and absent optional values. `allow_null` defaults to false on `Option` fields, while `allow_empty` defaults to true for strings. `required` takes precedence. `min_length` and `max_length` count UTF-8 bytes (Rust `str::len`), not characters or graphemes: `"é"` is 2 bytes, `"你"` is 3. Use `error_required`, `error_allow_null`, `error_allow_empty`, `error_min_length`, `error_max_length` and `error_regex` to choose messages. The default messages use the mapped column name. Regex uses Rust regex matching; use anchors for whole-string validation, and a valid pattern (invalid patterns can panic when validation initializes the regex). The field is not changed by validation.

```rust
use rquery_orm::{Entity, Validatable};
#[derive(Entity)]
#[table(name = "Users")]
pub struct User {
    #[key(is_identity = true)]
    pub id: i32,
    #[column(required, max_length = 30, error_required = "Username is required", error_max_length = "Max 30 chars")]
    pub username: String,
    #[column(regex = "^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}$", error_regex = "Invalid email format")]
    pub email: String,
}
fn main() {
    let user = User { id: 0, username: "".into(), email: "bad".into() };
    if let Err(errors) = user.validate() {
        for e in errors { println!("{e}"); }
    }
}
```

#### Nonblank and optional strings

Opt in with `#[column(not_blank)]` or `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` on recognized string fields, including supported optional strings. Present values for which Rust's Unicode-aware `trim().is_empty()` is true are rejected without mutation. `None` follows existing presence rules. The default message uses the mapped column name followed by ` cannot be blank`; a custom message requires the rule to be enabled. `not_blank = false` disables it. Existing required, empty, length and regex checks are unchanged; blank validation runs after regex.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Profiles")]
struct Profile {
    #[key(is_identity = true)]
    id: i32,
    #[column(required, not_blank, min_length = 2, max_length = 40,
             error_not_blank = "Enter a display name")]
    name: String,
    #[column(allow_null = true, allow_empty = false)]
    nickname: Option<String>,
}

fn main() {
    let mut p = Profile { id: 1, name: "  ".into(), nickname: None };
    assert_eq!(p.validate().unwrap_err(), vec!["Enter a display name".to_string()]);
    p.name = "Ada".into();
    assert!(p.validate().is_ok());
    p.nickname = Some("".into());
    assert_eq!(p.validate().unwrap_err(), vec!["nickname cannot be empty".to_string()]);
}
```

#### Signed integer bounds

Opt-in numeric bounds support direct `i32`, `i64`, `Option<i32>` and `Option<i64>` fields (not relations). Use `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` for a range. The available rules are `greater_than`, `greater_than_or_equal`, `less_than` and `less_than_or_equal`; use at most one lower and one upper bound. Bounds must be unsigned decimal integer literals without suffixes or separators, or canonical signed decimal strings (e.g. `"-10"`); out-of-range bounds and ranges admitting no representable integer are compile-time errors. Each rule accepts its corresponding `error_`-prefixed string message, only when that rule is present. By default the message uses the mapped column name, comparison and bound. Present values are compared without mutation; `None` follows the existing presence rules. No numeric bounds are enabled by default.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than_or_equal = "-10", less_than = 100)]
    score: i32,
    #[column(allow_null = true, greater_than = 0, less_than_or_equal = 5000)]
    quota: Option<i64>,
}

fn main() {
    let mut v = Limits { id: 1, score: -10, quota: None };
    assert!(v.validate().is_ok());
    v.score = 100;
    v.quota = Some(0);
    assert_eq!(v.validate().unwrap_err(), vec![
        "score must be less than 100".to_string(),
        "quota must be greater than 0".to_string(),
    ]);
}
```

#### Allowed literal values

Opt-in literal membership supports only direct `String` or `Option<String>` fields (not relations, aliases or qualified types). For example, declare `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]` on a status field. The unqualified direct `one_of` list must contain 1–64 regular or raw string literals without suffixes (a trailing comma is allowed); each decoded value must be 0–256 UTF-8 bytes and duplicate decoded values are rejected. Present values are compared by exact string equality without trimming, case folding, Unicode normalization or mutation. Empty strings and whitespace are valid listed members but do not waive earlier required, empty, length, regex or blank checks. Membership runs after `not_blank` and before the three string predicates; `None` follows the existing presence rules and is not compared. By default a nonmember gives the mapped column name followed by ` is not an allowed value`. `error_one_of` is an optional suffix-free string literal (including empty) only with `one_of`; each of the two items may occur at most once. No membership rule is enabled by default.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Orders")]
struct Order {
    #[key(is_identity = true)]
    id: i32,
    #[column(not_blank, one_of("Pending", "Paid"), error_one_of = "Invalid status")]
    status: String,
}

fn main() {
    let mut order = Order { id: 1, status: "Pending".into() };
    assert!(order.validate().is_ok());
    order.status = "pending".into();
    assert_eq!(order.validate().unwrap_err(), vec!["Invalid status".to_string()]);
}
```

#### Prefix, suffix and substring

Use `starts_with = "prefix"`, `ends_with = "suffix"` and `contains = "substring"` on direct `String`/`Option<String>` fields only (not relations, aliases or qualified types). Each rule takes one suffix-free string literal, 0–256 decoded UTF-8 bytes; each may appear once. `error_starts_with`, `error_ends_with`, `error_contains` are optional suffix-free string messages, only with the corresponding rule. Empty needles match every present string; comparisons are case-sensitive and perform no trimming, Unicode normalization or mutation. Defaults append ` has invalid prefix`, ` has invalid suffix` or ` is missing required substring` to the mapped column name. Missing optional values are not tested by these rules.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Documents")]
struct Document {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "INV-", ends_with = ".pdf", contains = "-2027-",
             error_ends_with = "Expected a PDF filename")]
    reference: String,
}

fn main() {
    let mut doc = Document { id: 1, reference: "INV-2027-001.pdf".into() };
    assert!(doc.validate().is_ok());
    doc.reference = "draft.txt".into();
    assert_eq!(doc.validate().unwrap_err(), vec![
        "reference has invalid prefix".to_string(),
        "Expected a PDF filename".to_string(),
        "reference is missing required substring".to_string(),
    ]);
}
```

For each present string, error order is required/empty, maximum length, minimum length, regex, `not_blank`, `one_of`, `starts_with`, `ends_with`, `contains`. Independent checks can return several messages. For absent optional values, only presence applies. Prefer `not_blank` over `required` alone for human-entered names; use membership for finite statuses; use the simple predicates rather than regex for literal patterns. Validate at the application boundary before persisting, and keep database constraints in place. Do not log original messages containing application-defined data in public logs. Decimal precision/scale, conditional and custom callback validators are not supported by these rules; they are future work, not examples of working APIs.

#### Repository validation and SQLite errors

Direct `Validatable::validate()` retains original messages. Ordinary repository INSERT and UPDATE reject invalid entities before repository write execution in all three engines. Unreleased returns `EntityValidationError::Rejected` with fixed Display `Entity validation failed`, without the original messages as source. This does not redefine returning-id, scoped INSERT, DELETE, mapping or native errors.

Ordinary SQLite explicit-key INSERT/UPDATE and key/entity DELETE have their own Busy and ConstraintViolation categories. Eligible ordinary generated-key INSERT classifies native statement-query/row-step BUSY/CONSTRAINT, not eligibility, preparation or extraction. Scoped explicit-key INSERT classifies only native statement-execution FK, primary-key and unique constraint codes into existing `SqliteInsertError::ConstraintViolation` (2104); other execution failures remain Execute, including BUSY, LOCKED, CHECK, NOTNULL and trigger constraints. Deferred COMMIT and cleanup retain separate contracts. No retry is implied. See the [SQLite guide](docs/sqlite.md) for details.

```rust
use rquery_orm::EntityValidationError;
if let Err(error) = repo.insert_async(&employee).await {
    if matches!(error.downcast_ref::<EntityValidationError>(), Some(EntityValidationError::Rejected)) {
        // Handle entity validation rejection.
    } else { return Err(error); }
}
```

### Dual repository and typed join

```rust
use rquery_orm::{on, GenericRepository, JoinType};
let pairs: Vec<(Employees, Countries)> =
    GenericRepository::<(Employees, Countries)>::new(db)
        .Select().Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
        .Top(10).to_list_async().await?;
```

This is the required-pair terminal. SQLite-specific optional-right, dictionary, returning-id and transaction callback APIs do not establish equivalent server APIs. See the [SQLite guide](docs/sqlite.md).

### Testing and compatibility

Latest integrated scoped error work: [CI #405](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53200936752) on `bcb5f1c0ebf10a1fad0296df7e7556fef8513c3e` succeeded. See [PR #51](https://github.com/LuigimonSoft/rquery-orm/pull/51) and [PR #50](https://github.com/LuigimonSoft/rquery-orm/pull/50) for scoped FK/duplicate-key classification and ordinary local INSERT cancellation characterization. This does not establish all-terminal or remote transaction acceptance.

Baseline `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`: [CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) passed 5/5 jobs, SQLite on Linux/macOS/Windows, PostgreSQL 16 (10 tests), SQL Server 2022 (11 tests), and Sonar. Existing regression success is not complete common acceptance. New documentation examples have not been compiled. See [evidence](docs/sqlite.md#verification-evidence), [changelog](CHANGELOG.md), [examples](examples/usage.rs) and [tests](tests/).

### License

MIT.

<a name="contributing"></a>

## How to contribute

Use the repository’s [issues](https://github.com/LuigimonSoft/rquery-orm/issues) and [pull requests](https://github.com/LuigimonSoft/rquery-orm/pulls) to discuss and propose changes. Consult the existing [tests](tests/) and [CI workflow](.github/workflows/ci.yml) when preparing changes. The workflow includes SQLite on Linux, macOS and Windows and integration tests against PostgreSQL and SQL Server services. Distinguish existing test coverage from tests actually executed; see the [SQLite verification evidence](docs/sqlite.md#verification-evidence).
