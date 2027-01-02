# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## Contents

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [Shared usage](#shared-usage)
- [Validation rules and examples](#validation-rules)
- [Typed DTO projection](#typed-projection)
- [Count and Any](#count-any)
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

### Typed ordering (single-entity queries)

These examples assume the mapped Employees table contains the indicated columns and an appropriate connection for the chosen backend. The first uses an individual field without a macro and adds the unique employee ID as an explicit tie-breaker. SQLite mapping remains opt-in.

```rust
use chrono::NaiveDateTime;
use rquery_orm::{DatabaseRef, Entity, GenericRepository, QueryExecutor};
use rquery_orm::query::OrderColumns;

#[derive(Entity, Debug)]
#[table(name = "Employees", sqlite)]
struct Employee {
    #[key(name = "EmployeeId")]
    employee_id: i32,
    #[column(name = "CountryId")]
    country_id: String,
    #[column(name = "HireDate")]
    hire_date: NaiveDateTime,
}

async fn latest_employees(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByDesc(Employee::columns().hire_date)?
        .ThenByAsc(Employee::columns().employee_id)?
        .Top(10)
        .to_list_async().await
}
```

In the second example, the group is ascending in the caller’s order: country first, then employee ID. Reuse the Employee type above.

```rust
use rquery_orm::{order_columns, DatabaseRef, GenericRepository, QueryExecutor};

async fn employees_by_country(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByAsc(order_columns!(Employee, country_id, employee_id))?
        .to_list_async().await
}
```

On `Query<T>`, `OrderByAsc` and `OrderByDesc` replace the preceding order; `ThenByAsc` and `ThenByDesc` append to an existing typed primary order. A group has one direction, preserves field order, and must be nonempty. Fields must belong to the same canonical base entity; unknown, ignored, ambiguous, unsupported or duplicate mapped columns are rejected. The setters consume the builder and return a `Result`; propagate errors with `?`. The existing raw `OrderBy(&str)` and generated string column constants remain available, unchanged and not deprecated. Raw ordering replaces typed ordering; this initial typed contract does not cover joined or aliased sources, `DualQuery`, arbitrary expressions, NULL ordering or collation equivalence.

[Post-merge CI #435](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53265836886) on the development source verified nine exact returned-ID sequences per run using a five-row local fixture with non-NULL integer ID, bucket and rank: SQLite on Linux, macOS and Windows, and PostgreSQL and SQL Server in Linux CI (45 assertions across five runs). They cover single/group ascending and descending order, mixed directions with an explicit tie-breaker, filtered Top(2), Top(4), Top(0), and raw replacement. The fixture does not establish date, string collation or NULL ordering behavior. The README examples have not been independently compiled as a standalone consumer.

<a name="typed-projection"></a>

### Typed DTO projection (single-entity queries)

Use `#[derive(Projection)]` to select only the requested fields into an owned DTO. The following independent example assumes an Employees table with the exact indicated mapped columns and types (including nullable Nickname) and an appropriate existing connection. SQLite mapping is opt-in on the base entity. The SQL filter and typed order are configured before the consuming `Select::<EmployeeSummary>()?` transition.

```rust
use rquery_orm::{condition, DatabaseRef, Entity, GenericRepository, Projection, QueryExecutor};
use rquery_orm::query::OrderColumns;

#[derive(Entity, Debug)]
#[table(name = "Employees", sqlite)]
struct DirectoryEmployee {
    #[key(name = "EmployeeId")]
    id: i32,
    #[column(name = "FirstName")]
    first_name: String,
    #[column(name = "CountryId")]
    country_id: String,
    #[column(name = "Nickname", allow_null)]
    nickname: Option<String>,
}

#[derive(Projection, Debug)]
#[projection(entity = DirectoryEmployee)]
struct EmployeeSummary {
    id: i32,
    #[projection(source = first_name)]
    display_name: String,
    nickname: Option<String>,
}

async fn employee_summaries(db: DatabaseRef) -> anyhow::Result<Vec<EmployeeSummary>> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    Ok(repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .OrderByAsc(DirectoryEmployee::columns().id)?
        .Top(10)
        .Select::<EmployeeSummary>()?
        .to_list_async().await?)
}
```

The DTO field name may differ from the entity field name: `#[projection(source = first_name)]` names the Rust field, not the database column. The selected fields must be distinct, directly accessible, belong to the same base entity, and have the same semantic type (direct i32, i64, bool or String, and their Option forms). Type aliases of these same types are allowed; coercion, arbitrary expressions, computed fields, relations and unsupported types such as dates or Decimal are not. The projection preserves DTO declaration order and uses internal result aliases. Unselected fields are not materialized.

Reuse the types and imports above. A projected query has checked SQL generation, list and single-row terminals. The latter returns at most one row (so Top(5) is clamped to one); the explicit unique-ID order makes this example deterministic. `try_to_sql()` returns SQL and parameters for inspection and does not execute the query.

```rust
async fn first_summary(db: DatabaseRef) -> anyhow::Result<Option<EmployeeSummary>> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    let projected = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .OrderByAsc(DirectoryEmployee::columns().id)?
        .Top(5)
        .Select::<EmployeeSummary>()?;
    let (_sql, _params) = projected.try_to_sql()?;
    Ok(projected.to_single_async().await?)
}
```

The initial contract is limited to a canonical single base table; joins, raw ordering, aliased sources, DualQuery, grouping and arbitrary projection expressions are not supported. `ProjectionError` (in `rquery_orm::query`) distinguishes invalid plans and malformed results such as missing or duplicate aliases, required NULL, incompatible native type or failed reads. An optional selected value preserves None. DTO-specific SQL Server reads use the native conversion API; the current tests do not establish metadata equivalence for differently typed NULL values. Negative Top is rejected; Top(0) returns an empty list or None after validating the plan, configured backend and SQLite opt-in, without I/O (not a live connection check). Existing entity terminals remain unchanged.

<a name="count-any"></a>

### Count and Any (single-entity queries)

Use `CountAsync()` for the number of matching rows (i64), including rows with NULL in unselected columns, and `AnyAsync()` for existence (bool). Reuse DirectoryEmployee and the repository imports above. Each terminal consumes a fresh Query and returns a typed `AggregateError` on failure; there is no entity or DTO materialization.

```rust
async fn employee_cardinality(db: DatabaseRef) -> anyhow::Result<(i64, i64, bool)> {
    let repo = GenericRepository::<DirectoryEmployee>::new(db);
    let count: i64 = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .CountAsync().await?;
    let capped: i64 = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .Top(10)
        .CountAsync().await?;
    let any: bool = repo.Select()
        .Where(condition!(DirectoryEmployee::country_id == "Mex"))
        .AnyAsync().await?;
    Ok((count, capped, any))
}
```

Count uses native COUNT_BIG(*) on SQL Server and COUNT(*) on PostgreSQL/SQLite. A positive Top caps Count, while it does not change Any (native EXISTS). Top(0) returns 0 or false after validating the plan, configured backend and SQLite mapping opt-in, without a live connection check. Negative Top is rejected. Existing filter bindings are retained; valid typed order is immaterial to cardinality. Raw order, joins and noncanonical table names are rejected. The result must be exactly one non-null native scalar row/column, with correct native type and a nonnegative count. These terminals are on Query<T>, not ProjectedQuery or DualQuery; grouping, distinct, sum, average and broader aggregate semantics are outside this initial contract.

[Integrated DTO/Count/Any PR CI #446](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53341793483) passed all five jobs including Sonar: the dedicated Linux general job verified 1 DTO legacy case, 14 behavior tests and 22 isolated compile fixtures, the existing local PostgreSQL/SQL Server fixture and native scalar contracts, and SQLite regression jobs on Linux, macOS and Windows (including Count/Any). These are scoped repository tests, not standalone compilation of these README examples or evidence of cross-platform DTO-specific, engine-wide or performance parity.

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

#### Conditional presence

Use `required_when = "is_company"` on direct `String` or `Option<String>` fields; the trigger must be a different ordinary direct `bool` field of the same struct, named by its Rust field name (not its mapped column name). Ordinary Unicode identifiers are accepted; aliases, qualified target types, relations, raw or qualified trigger names and `Option<bool>` triggers are not supported. When true, the rule rejects an empty string or `None`; when false, all legacy rules still apply, including `allow_null = false` by default. Unconditional `required` wins over this rule; conditional presence wins over the legacy null/empty error. It does not reject whitespace by itself; use `not_blank` for that. The default message is the mapped column name followed by ` is required`; optional `error_required_when` is a suffix-free string literal only with this rule. Each item may occur once per field.

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Customers")]
struct Customer {
    #[key(is_identity = true)]
    id: i32,
    is_company: bool,
    #[column(allow_null = true, required_when = "is_company",
             error_required_when = "Tax number required")]
    tax_number: Option<String>,
}

fn main() {
    let mut customer = Customer { id: 1, is_company: false, tax_number: None };
    assert!(customer.validate().is_ok());
    customer.is_company = true;
    assert_eq!(customer.validate().unwrap_err(), vec!["Tax number required".to_string()]);
    customer.tax_number = Some("".into());
    assert_eq!(customer.validate().unwrap_err(), vec!["Tax number required".to_string()]);
    customer.tax_number = Some("TAX-123".into());
    assert!(customer.validate().is_ok());
}
```

#### Named synchronous custom validators

Use `custom = "function_name"` on ordinary direct `String`, `i32`, `i64`, `bool` or their direct `Option` forms. A safe compatible synchronous function pointer is required: `fn(&str) -> bool` for strings (including optional strings), or `fn(&i32) -> bool`, `fn(&i64) -> bool`, `fn(&bool) -> bool` for the respective types. Each present value invokes its callback once, after every existing check for that field, even if empty or another check has failed. Absent optional values never invoke it, even if required or conditionally required. `true` adds no error; `false` adds one mapped-column message ending in ` fails custom validation` or the optional suffix-free literal `error_custom`. Each item may occur once, and the message requires the rule.

Choose an ordinary named path (local, module, `crate::`, `self::`, `super::`, including Unicode identifiers), not call syntax, a closure expression, raw identifier, whitespace, qualified trait or explicit generic/turbofish syntax. Safe compatible typing rejects async and unsafe function signatures and incompatible argument/return types, but cannot prove purity or exclude every inferred compatible generic function or named pointer constant. Callbacks must be deterministic, bounded, non-panicking and free of I/O; the macro does not catch panics or enforce purity. Relations, aliases and qualified field types are not supported. Reuse simple application rules, not database constraints or checks requiring external state.

```rust
use rquery_orm::{Entity, Validatable};

mod validators {
    pub fn internal_code(value: &str) -> bool {
        value.starts_with("CODE-") && value.len() == 8
    }
}

#[derive(Entity)]
#[table(name = "Customers")]
struct Customer {
    #[key(is_identity = true)]
    id: i32,
    is_company: bool,
    #[column(allow_null = true, required_when = "is_company",
             custom = "crate::validators::internal_code",
             error_custom = "Invalid internal code")]
    code: Option<String>,
}

fn main() {
    let mut customer = Customer { id: 1, is_company: false, code: None };
    assert!(customer.validate().is_ok());
    customer.is_company = true;
    assert_eq!(customer.validate().unwrap_err(), vec!["code is required".to_string()]);
    customer.code = Some("".into());
    assert_eq!(customer.validate().unwrap_err(), vec![
        "code is required".to_string(),
        "Invalid internal code".to_string(),
    ]);
    customer.code = Some("CODE-123".into());
    assert!(customer.validate().is_ok());
}
```

#### Numeric and Boolean callbacks

The same rule supports signed integers and booleans, including their direct optional forms. Prefer built-in bounds for ordinary comparisons; reserve callbacks for reusable application-specific checks.

```rust
use rquery_orm::{Entity, Validatable};

fn even(value: &i32) -> bool { *value % 2 == 0 }
fn multiple_of_ten(value: &i64) -> bool { *value % 10 == 0 }
fn confirmed(value: &bool) -> bool { *value }

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than = 0, custom = "even")]
    quantity: i32,
    #[column(allow_null = true, custom = "multiple_of_ten")]
    quota: Option<i64>,
    #[column(custom = "confirmed", error_custom = "Confirmation required")]
    accepted: bool,
}

fn main() {
    let mut limits = Limits { id: 1, quantity: 2, quota: None, accepted: true };
    assert!(limits.validate().is_ok());
    limits.quantity = -1;
    limits.quota = Some(11);
    limits.accepted = false;
    assert_eq!(limits.validate().unwrap_err(), vec![
        "quantity must be greater than 0".to_string(),
        "quantity fails custom validation".to_string(),
        "quota fails custom validation".to_string(),
        "Confirmation required".to_string(),
    ]);
}
```

#### Same-struct field comparisons

Use `greater_than_field`, `greater_than_or_equal_field`, `less_than_field`, `less_than_or_equal_field` for ordered comparisons of direct `i32` or `i64` fields and their direct `Option` forms. `equal_to_field` and `not_equal_to_field` also support direct `String` and `bool` and their direct `Option` forms. Both fields must have the same supported inner type; direct/direct, direct/optional, optional/direct and optional/optional operands are allowed. There are no casts. Each rule compares only when both values are present. If either is `None`, it skips that comparison; existing presence checks (including `required`, `required_when` and `allow_null`) still apply independently. Present empty strings participate; strings compare exactly, with no trimming, case folding, Unicode normalization or mutation.

Each comparison references a different ordinary non-relation field of the same struct by its exact Rust field name, not its mapped column name. Forward and backward references and ordinary Unicode identifiers are supported. Raw identifiers, qualified paths, whitespace, self/unknown references, differently named aliases and qualified types are rejected; the macro recognizes the supported syntactic type spellings and cannot prove semantic name resolution or reject every shadowed type name. Each operator and its optional corresponding `error_<operator>_field` suffix-free string literal (for example `error_equal_to_field`) may occur once; an error message requires its rule. Distinct rules are independent even if contradictory or reciprocal, with no dependency recursion. Default messages use the mapped left column name, comparison phrase and exact Rust right field name, never the field values. The explicit message overrides that default.

##### Ordered field comparisons

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Limits")]
struct Limits {
    #[key(is_identity = true)]
    id: i32,
    minimum: i32,
    #[column(allow_null = true)]
    maximum: Option<i32>,
    #[column(greater_than_field = "minimum", less_than_or_equal_field = "maximum")]
    value: i32,
    strict_max: i32,
    #[column(allow_null = true, greater_than_or_equal_field = "minimum",
             less_than_field = "strict_max")]
    optional: Option<i32>,
}

fn main() {
    let mut limits = Limits { id: 1, minimum: 1, maximum: None,
        value: 2, strict_max: 5, optional: None };
    assert!(limits.validate().is_ok());

    limits.value = 1;
    limits.maximum = Some(0);
    limits.optional = Some(5);
    assert_eq!(limits.validate().unwrap_err(), vec![
        "value must be greater than field minimum".to_string(),
        "value must be less than or equal to field maximum".to_string(),
        "optional must be less than field strict_max".to_string(),
    ]);

    limits.value = 2;
    limits.maximum = Some(5);
    limits.optional = Some(0);
    assert_eq!(limits.validate().unwrap_err(), vec![
        "optional must be greater than or equal to field minimum".to_string(),
    ]);
}
```

##### Equality and inequality of fields

```rust
use rquery_orm::{Entity, Validatable};

#[derive(Entity)]
#[table(name = "Requests")]
struct Request {
    #[key(is_identity = true)]
    id: i32,
    #[column(name = "Code", required, equal_to_field = "confirmation",
             error_equal_to_field = "Codes differ", not_equal_to_field = "reserved")]
    code: String,
    #[column(allow_null = true)]
    confirmation: Option<String>,
    reserved: String,
    #[column(equal_to_field = "expected")]
    accepted: bool,
    expected: bool,
}

fn main() {
    let mut request = Request { id: 1, code: "A".into(),
        confirmation: None, reserved: "B".into(), accepted: true, expected: true };
    assert!(request.validate().is_ok());

    request.code = "".into();
    request.confirmation = Some("X".into());
    request.reserved = "".into();
    request.accepted = false;
    assert_eq!(request.validate().unwrap_err(), vec![
        "Code is required".to_string(),
        "Codes differ".to_string(),
        "Code must not be equal to field reserved".to_string(),
        "accepted must be equal to field expected".to_string(),
    ]);
}
```

These rules are opt-in and operate only on the in-memory entity. Date comparisons, Decimal precision/scale, other numeric types and arbitrary predicates are outside this increment. They are not database constraints.

For each present string, error order is required/conditional presence/empty, maximum length, minimum length, regex, `not_blank`, `one_of`, `starts_with`, `ends_with`, `contains`, then field comparisons in the fixed order GT/GTE/LT/LTE/EQ/NE when enabled, then custom. Numeric bounds also precede field comparisons, then custom. Independent checks can return several messages; absent optional values only follow presence rules. Prefer `not_blank` for human-entered names, membership for finite statuses and simple predicates for literal patterns. Validate at the application boundary and retain database constraints. Do not log original messages containing application-defined data in public logs. General conditional predicates, async validators, Decimal precision/scale and structured error objects are not implemented by these increments.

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
