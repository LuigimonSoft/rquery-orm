# rquery-orm

[English](README.md) | [Español](README.es.md) | [Français](README.fr.md) | [简体中文](README.zh-CN.md)

## 目录

- [SQLite](#sqlite)
- [PostgreSQL](#postgresql)
- [SQL Server](#sql-server)
- [通用用法](#shared-usage)
- [验证规则与示例](#validation-rules)
- [类型化 DTO 投影](#typed-projection)
- [Count 和 Any](#count-any)
- [如何贡献](#contributing)

轻量级 Rust ORM，提供 SQL 风格查询构建器、实体派生、行映射和异步仓储。本指南描述 Unreleased 开发源码，而非已发布的软件包。各数据库后端的语义有所不同。

## SQLite

### 连接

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

独立的 `":memory:"` 连接拥有各自的数据库；共享句柄指向同一连接。显式异步关闭会使共享句柄失效。初始 busy timeout 为每个连接 2,000 毫秒，并非整个操作的截止时间。已派发的操作可能在取消后完成。

### 实体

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

SQLite 映射需要显式启用。支持按名称和前缀映射；被忽略的非键字段及关系字段使用 `Default`，不会自动加载关系。

### 功能与限制

SQLite 支持 SELECT、绑定参数过滤、INNER/LEFT JOIN、右侧可选的 LEFT JOIN、符合条件的单键字典、显式键 INSERT/UPDATE、简单键查找和 DELETE，以及符合条件的复合键实体 DELETE。复合键查找要求在 DSL 中提供所有键谓词。拒绝标量复合键查找和 DELETE。生成整数键的 INSERT 使用独立终结方法。事务回调仅提供作用域内的 INSERT，而非完整 CRUD。当前没有公开的版本化迁移 API；CREATE TABLE 原型测试不能证明迁移功能已受支持。参见英文 [SQLite 指南](docs/sqlite.md)。

## PostgreSQL

### 连接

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

仅为本地示例凭据。PostgreSQL 使用位置占位符及现有服务器仓储 API。参见[集成测试](tests/it_pg.rs)。

## SQL Server

### 连接

使用 `connect_mssql`；签名和可执行示例参见[连接实现](src/db.rs)和[集成测试](tests/it_mssql.rs)。SQL Server 使用自身的参数占位符。连接示例并非生产环境 TLS 指南。

<a name="shared-usage"></a>

## 通用用法

### 安装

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

请调整本地路径。开发清单声明 ORM 0.1.0 和本地宏 1.1.0。包含全部三个驱动，没有独立选择后端的 Cargo features。SQLite 使用内置引擎的 rusqlite 0.32.1。已发布版本号相同并不证明 Unreleased 功能可用。对 `DbKind` 和 `DatabaseRef` 的穷尽匹配必须处理 `Sqlite` 或通配分支。

为保证开发可复现，请使用确切的基准检出版本并保留 ORM 的 Cargo.lock；使用该库的应用必须保留自己的锁文件。匹配的宏从随附源代码构建，并须先于未来的 ORM 发布。兼容性基准是已发布的 ORM 1.0.0，而非开发清单中的版本。新增枚举变体会破坏穷尽匹配的兼容性；建议由项目所有者审查 ORM 2.0.0 版本，尚未批准或宣布发布。

### 声明实体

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

面向服务器的历史 identity 键示例。SQLite 普通 INSERT 要求显式非 identity 键。以下历史片段假设应用已定义实体和字段，包括 Countries 和 country_id；它们并非一个独立应用。

### 构建查询

```rust
use rquery_orm::{col, on, condition, GenericRepository, JoinType, QueryExecutor};
let repo = GenericRepository::<Employees>::new(db);
let rows = repo.Select()
    .Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
    .Where(condition!(Employees::country_id == "Mex"))
    .OrderBy("Employees.HireDate DESC")
    .Top(10).to_list_async().await?;
```

### 类型化排序（单实体查询）

这些示例假设映射后的 Employees 表包含所示列，并已获得所选数据库引擎的适当连接。第一个示例无需宏即可使用单个字段，并将唯一的员工 ID 作为明确的相同值排序依据。SQLite 映射仍需显式启用。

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

第二个示例按照调用者指定的顺序对字段组升序排序：先按国家，再按员工 ID。复用上面的 Employee 类型。

```rust
use rquery_orm::{order_columns, DatabaseRef, GenericRepository, QueryExecutor};

async fn employees_by_country(db: DatabaseRef) -> anyhow::Result<Vec<Employee>> {
    let repo = GenericRepository::<Employee>::new(db);
    repo.Select()
        .OrderByAsc(order_columns!(Employee, country_id, employee_id))?
        .to_list_async().await
}
```

在 `Query<T>` 中，`OrderByAsc` 和 `OrderByDesc` 替换之前的排序；`ThenByAsc` 和 `ThenByDesc` 在已有的类型化主排序之后追加排序条件。每组只有一个排序方向，保留字段顺序，且不能为空。字段必须属于同一个规范基础实体；未知、忽略、有歧义、不受支持或重复的映射列会被拒绝。这些方法消耗查询构建器并返回 `Result`；可用 `?` 传播错误。现有的 `OrderBy(&str)` 和生成的字符串列常量仍然可用，未更改，也未弃用。文本排序会替换类型化排序；此初始类型化契约不涵盖连接或别名数据源、`DualQuery`、任意表达式、NULL 排序或排序规则等价性。

开发源码的[合并后 CI #435](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53265836886) 使用五行本地测试数据，其中 ID、分组和排名均为非 NULL 整数，每次运行验证九个精确的返回 ID 序列：Linux、macOS 和 Windows 上的 SQLite，以及 Linux CI 中的 PostgreSQL 和 SQL Server（五次运行共 45 个断言）。覆盖单字段和分组升序、降序，带明确相同值排序依据的混合方向、过滤后的 Top(2)、Top(4)、Top(0) 以及文本排序替换。该数据集不能证明日期、字符串排序规则或 NULL 排序的行为。README 示例尚未作为独立的消费端应用进行编译验证。

<a name="typed-projection"></a>

### 类型化 DTO 投影（单实体查询）

使用 `#[derive(Projection)]` 仅将需要的字段读入拥有自身值的 DTO。下面的独立示例假定 Employees 表包含所示的映射列和类型（包括可为空的 Nickname），并已有适合的连接。SQLite 映射仍需在基础实体上显式启用。SQL 筛选和类型化排序在消耗原查询的 `Select::<EmployeeSummary>()?` 转换之前配置。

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

DTO 字段名可以不同于实体字段名：`#[projection(source = first_name)]` 指向 Rust 字段，而非数据库列。选择的字段必须互不重复、可直接访问、属于同一基础实体，且语义类型相同（直接 i32、i64、bool 或 String 及其 Option 形式）。支持这些相同类型的别名；不支持强制转换、任意表达式、计算字段、关系以及日期或 Decimal 等未支持类型。投影按 DTO 声明顺序使用内部结果别名。未选择字段不会被物化。

复用上面的类型和导入。投影查询提供经过检查的 SQL 生成以及列表、单行终结操作。单行操作最多返回一行（因此 Top(5) 会被限制为 1）；显式按唯一 ID 排序使此示例具备确定性。`try_to_sql()` 返回供检查的 SQL 和参数，并不执行查询。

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

初始契约仅支持规范的单一基础表，不支持连接、原始排序、带别名的数据源、DualQuery、分组或任意投影表达式。`ProjectionError`（位于 `rquery_orm::query`）区分无效查询计划及异常结果，例如缺失或重复的别名、必需值为 NULL、原生类型不兼容或读取失败。已选择的可选值保留 None。SQL Server 的 DTO 读取使用原生转换 API；现有测试尚未验证不同类型 NULL 值的元数据等价性。拒绝负数 Top；Top(0) 在验证计划、已配置后端和 SQLite 映射启用状态后，不进行 I/O 即返回空列表或 None（不是实时连接检查）。已有实体终结操作保持不变。

<a name="count-any"></a>

### Count 和 Any（单实体查询）

使用 `CountAsync()` 获取匹配行数（i64），包括未选择列中含 NULL 的行；使用 `AnyAsync()` 检查是否存在匹配行（bool）。复用上面的 DirectoryEmployee 和仓储导入。每个终结操作消耗一个新的 Query，失败时返回类型化的 `AggregateError`；不会物化实体或 DTO。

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

Count 在 SQL Server 使用原生 COUNT_BIG(*)，在 PostgreSQL/SQLite 使用 COUNT(*)。正数 Top 限制 Count，但不改变 Any（原生 EXISTS）的存在性结果。Top(0) 在验证计划、已配置后端和 SQLite 映射启用状态后返回 0 或 false，不检查实时连接。拒绝负数 Top。保留已有筛选参数绑定；有效的类型化排序不影响基数。拒绝原始排序、连接和非规范表名。结果必须恰好包含一行一列非 NULL 的原生标量，原生类型正确且计数非负。这些终结操作属于 Query<T>，而非 ProjectedQuery 或 DualQuery；分组、distinct、求和、平均值和更广泛的聚合语义不属于初始契约。

[DTO/Count/Any 集成 PR CI #446](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53341793483) 通过全部五个任务（包括 Sonar）：专门的 Linux 通用任务验证 1 个 DTO 旧行为用例、14 个行为测试和 22 个独立编译用例、现有 PostgreSQL/SQL Server 本地夹具及原生标量契约，以及 Linux、macOS 和 Windows 上的 SQLite 回归任务（包括 Count/Any）。这些是限定范围的仓库测试，并不证明这些 README 示例可独立编译，也不证明 DTO 专项跨平台、各引擎全面或性能等价。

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

最后一个片段假设别名 E 已建立。绑定不可信值；标识符、别名和 OrderBy 片段必须可信。各方言限制仍适用。SQLite 单结果保留 Top(0)，服务器历史行为则替换为 Top(1)。

### 插入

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

此 identity 示例面向服务器。SQLite 生成整数键要求使用 `insert_returning_id_async` 并满足其物理模式前提。

### 更新

```rust
let mut e = rows[0].clone();
e.last_name = "Updated".into();
repo.update_async(&e).await?;
```

假设结果非空。

### 删除

```rust
use rquery_orm::val;
repo.delete_by_key_async(val!(e.employee_id)).await?;
```

标量终结方法仅用于适当的简单键。PostgreSQL 和 SQL Server 对复合键元数据保留按首键进行标量查找和 DELETE 的历史行为；这并非完整复合键行为。复合键查找应使用完整谓词。需要物理唯一性；写入后的受影响行数错误不保证回滚。触发器可能影响其他行。

<a name="validation-rules"></a>

### 验证

这些相互独立的示例演示无需数据库的直接验证。请使用本地开发源码；示例依据源码编写，但尚未作为独立的使用方程序编译。宏生成的代码引用 `tiberius::Row`、`tokio_postgres::Row`，使用正则时还引用 `regex::Regex`；请声明 [SQLite 指南](docs/sqlite.md#status-and-installation) 中所述的兼容直接依赖，正则示例还需 `regex = "1"`。

#### 存在性、长度与正则表达式

`required` 拒绝空字符串和缺失的可选值。`Option` 字段的 `allow_null` 默认为 false，字符串的 `allow_empty` 默认为 true。`required` 优先。`min_length` 和 `max_length` 计算 UTF-8 字节数（Rust `str::len`），而非字符数或字素簇数：`"é"` 占 2 字节，`"你"` 占 3 字节。使用 `error_required`、`error_allow_null`、`error_allow_empty`、`error_min_length`、`error_max_length` 和 `error_regex` 定义消息。默认消息使用映射后的列名。正则表达式使用 Rust 的匹配语义；验证整个字符串时应使用锚点，并确保模式有效（无效模式可能在验证初始化正则时触发 panic）。验证不会修改字段。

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

#### 非空白及可选字符串

在受支持的字符串字段（包括受支持的可选字符串）上使用 `#[column(not_blank)]` 或 `#[column(not_blank = true, error_not_blank = "Name cannot be blank")]` 启用规则。如果存在的值经 Rust 支持 Unicode 空白字符的 `trim().is_empty()` 检查返回 true，则拒绝该值，但不修改原值。`None` 遵循现有存在性规则。默认消息由映射后的列名加上 ` cannot be blank` 组成；自定义消息要求启用该规则。`not_blank = false` 禁用规则。现有存在性、空字符串、长度和正则检查不变；空白检查在正则检查之后执行。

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

#### 有符号整数边界

可选的数值边界规则支持直接声明的 `i32`、`i64`、`Option<i32>` 和 `Option<i64>` 字段（不支持关系字段）。使用 `#[column(greater_than_or_equal = 0, less_than = 100, error_less_than = "Value must be below 100")]` 定义区间。可用规则为 `greater_than`、`greater_than_or_equal`、`less_than` 和 `less_than_or_equal`；最多使用一个下界和一个上界。边界必须是无符号、无后缀或分隔符的十进制整数字面量，或规范的带符号十进制字符串（例如 `"-10"`）；超出字段类型范围的边界或不存在可表示整数的区间会导致编译错误。每条规则仅在声明时才接受对应的带 `error_` 前缀的字符串消息。默认消息使用映射后的列名、比较关系和边界值。存在的值在比较时不会被修改；`None` 遵循现有存在性规则。默认不启用任何数值边界。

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

#### 允许的字面量值

可选的字面量成员检查只支持直接声明的 `String` 或 `Option<String>` 字段（不支持关系字段、别名或限定类型）。例如，在状态字段上声明 `#[column(one_of("Pending", "Paid"), error_one_of = "Invalid status")]`。直接且未限定的 `one_of` 列表必须包含 1 至 64 个无后缀的普通或原始字符串字面量（允许尾随逗号）；每个解码值为 0 至 256 个 UTF-8 字节，不允许重复的解码值。存在的值按精确字符串相等比较，不去除空白、不折叠大小写、不进行 Unicode 规范化，也不修改原值。空字符串和空白字符若列在列表中则是有效成员，但不跳过之前的存在性、空字符串、长度、正则和空白检查。成员检查在 `not_blank` 之后、三个字符串谓词之前执行；`None` 遵循现有存在性规则，不进行比较。默认情况下，不在列表中的值会产生映射后的列名加上 ` is not an allowed value` 的消息。`error_one_of` 是仅可与 `one_of` 一起使用的无后缀可选字符串字面量（允许空字符串）；这两个属性项各自最多声明一次。默认不启用任何成员检查规则。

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

#### 前缀、后缀与子串

仅在直接声明的 `String`/`Option<String>` 字段上使用 `starts_with = "prefix"`、`ends_with = "suffix"` 和 `contains = "substring"`（不支持关系字段、别名或限定类型）。每条规则接收一个无后缀字符串字面量，解码后为 0–256 个 UTF-8 字节；每条规则最多出现一次。`error_starts_with`、`error_ends_with` 和 `error_contains` 是可选的无后缀字符串消息，只能与对应规则一起使用。空模式匹配所有存在的字符串；比较区分大小写，不去除空白、不规范化 Unicode，也不修改原值。默认消息在映射列名后追加 ` has invalid prefix`、` has invalid suffix` 或 ` is missing required substring`。这些规则不比较缺失的可选值。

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

#### 条件存在性

在直接 `String` 或 `Option<String>` 字段上使用 `required_when = "is_company"`；触发字段必须是同一结构体中的另一个普通直接 `bool` 字段，使用 Rust 字段名而非映射列名。支持普通 Unicode 标识符；不支持别名、限定目标类型、关系字段、raw 或限定触发名称以及 `Option<bool>` 触发字段。触发值为真时拒绝空字符串或 `None`；为假时仍执行所有原有规则，包括默认的 `allow_null = false`。无条件 `required` 优先；条件存在性优先于原有 null/空字符串错误。该规则本身不拒绝空白字符；请使用 `not_blank`。默认消息为映射后的列名加 ` is required`；可选的 `error_required_when` 是无后缀字符串字面量，仅能与规则一起使用。每个字段中每项最多出现一次。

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

#### 命名的同步自定义验证器

在普通直接 `String`、`i32`、`i64`、`bool` 字段或其直接 `Option` 形式上使用 `custom = "function_name"`。要求兼容的安全同步函数指针：字符串（包括可选字符串）使用 `fn(&str) -> bool`，对应类型使用 `fn(&i32) -> bool`、`fn(&i64) -> bool`、`fn(&bool) -> bool`。每个存在的值在该字段所有原有检查之后调用回调一次，即使值为空或另一项检查失败。可选值缺失时绝不调用回调，即使该值必填或有条件必填。`true` 不增加错误；`false` 增加一条由映射列名加 ` fails custom validation` 构成的消息，或可选的无后缀字面量 `error_custom`。每一项最多出现一次；消息要求启用规则。

选择普通命名路径（局部、模块、`crate::`、`self::`、`super::`，包括 Unicode 标识符），不支持调用表达式、闭包表达式、raw 标识符、空白字符、限定 trait 或显式泛型/turbofish 语法。兼容的安全类型检查拒绝 async 和 unsafe 函数签名以及不兼容的参数或返回类型，但不能证明纯度，也不能排除所有经推断而兼容的泛型函数或命名函数指针常量。回调必须确定、有界、不触发 panic 且无 I/O；宏不捕获 panic，也不强制纯度。不支持关系、别名和限定字段类型。应复用简单应用规则，而不是数据库约束或依赖外部状态的检查。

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

#### 数值和布尔回调

同一规则支持有符号整数和布尔值，包括其直接可选形式。普通比较优先使用内置界限规则；回调用于可复用的应用专用检查。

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

#### 同一结构体的字段比较

使用 `greater_than_field`、`greater_than_or_equal_field`、`less_than_field`、`less_than_or_equal_field` 对直接 `i32` 或 `i64` 字段及其直接 `Option` 形式进行有序比较。`equal_to_field` 和 `not_equal_to_field` 还支持直接 `String` 和 `bool` 及其直接 `Option` 形式。两个字段必须具有相同的受支持内部类型；支持直接/直接、直接/可选、可选/直接、可选/可选操作数。不进行类型转换。每条规则仅在两个值都存在时比较；任一值为 `None` 时跳过该比较，原有存在性规则（包括 `required`、`required_when` 和 `allow_null`）仍分别执行。存在的空字符串参与比较；字符串精确比较，不裁剪空白、不改变大小写、不进行 Unicode 规范化，也不修改原值。

每个比较引用同一结构体中另一个普通非关系字段，使用其确切 Rust 字段名而非映射列名。支持向前、向后引用和普通 Unicode 标识符。拒绝 raw 标识符、限定路径、空白、自引用或未知引用、不同名称的别名以及限定类型；宏识别受支持的类型语法拼写，无法证明语义名称解析或拒绝所有被遮蔽的类型名。每个运算符及对应可选无后缀字符串字面量 `error_<operator>_field`（例如 `error_equal_to_field`）最多出现一次；消息要求启用规则。不同规则彼此独立，即使矛盾或相互引用，也不递归遍历依赖。默认消息使用映射左列名、比较短语和确切右侧 Rust 字段名，绝不包含字段值。显式消息替换默认消息。

##### 字段的有序比较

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

##### 字段相等与不等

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

这些规则为显式启用规则，仅对内存中的实体执行。日期比较、Decimal 精度/小数位数、其他数值类型及任意谓词不属于本次增量。这些规则不是数据库约束。

对于每个存在的字符串，错误顺序为必填/条件存在性/空字符串、最大长度、最小长度、正则、`not_blank`、`one_of`、`starts_with`、`ends_with`、`contains`，随后是已启用的字段比较（固定顺序 GT/GTE/LT/LTE/EQ/NE），最后是 custom。数值界限也先于字段比较和 custom。独立检查可能返回多个消息；可选值缺失时仅遵循存在性规则。人工输入的姓名优先使用 `not_blank`，有限状态使用成员检查，字面模式使用简单谓词。在应用边界验证并保留数据库约束。不要在公开日志中记录含应用自定义数据的原始消息。这些增量尚未实现通用条件谓词、async 验证器、Decimal 精度/小数位数和结构化错误对象。

#### 仓储验证与 SQLite 错误

直接调用 `Validatable::validate()` 保留原始消息。三个后端的普通仓储 INSERT 和 UPDATE 均在仓储写入执行前拒绝无效实体。Unreleased 返回 `EntityValidationError::Rejected`，固定 Display 为 `Entity validation failed`，不将原始消息保留为错误源。这不重新定义 returning-id、事务作用域 INSERT、DELETE、映射或原生错误。

SQLite 普通显式键 INSERT/UPDATE 和按键或实体 DELETE 各有 Busy 和 ConstraintViolation 错误类别。符合条件的普通生成键 INSERT 对语句查询及行迭代产生的原生 BUSY/CONSTRAINT 分类，不涉及资格检查、语句准备或值提取。事务作用域内显式键 INSERT 仅将语句执行时原生外键、主键和唯一约束错误代码归类为现有 `SqliteInsertError::ConstraintViolation` (2104)；其他执行错误仍为 Execute，包括 BUSY、LOCKED、CHECK、NOTNULL 和触发器约束错误。延迟 COMMIT 与清理仍遵循各自契约。不意味着自动重试。详见 [SQLite 指南](docs/sqlite.md)。

```rust
use rquery_orm::EntityValidationError;
if let Err(error) = repo.insert_async(&employee).await {
    if matches!(error.downcast_ref::<EntityValidationError>(), Some(EntityValidationError::Rejected)) {
        // Handle entity validation rejection.
    } else { return Err(error); }
}
```

### 双实体仓储与类型化连接

```rust
use rquery_orm::{on, GenericRepository, JoinType};
let pairs: Vec<(Employees, Countries)> =
    GenericRepository::<(Employees, Countries)>::new(db)
        .Select().Join(JoinType::Left, on!(Employees::country_id == Countries::country_id))
        .Top(10).to_list_async().await?;
```

这是必需实体对终结方法。SQLite 专用的右侧可选、字典、returning-id 和事务回调 API 并不证明服务器存在等效 API。参见 [SQLite 指南](docs/sqlite.md)。

### 测试与兼容性

最近集成的事务作用域错误工作：[CI #405](https://github.com/LuigimonSoft/rquery-orm/actions/runs/53200936752) 在 `bcb5f1c0ebf10a1fad0296df7e7556fef8513c3e` 上成功。参见 [PR #51](https://github.com/LuigimonSoft/rquery-orm/pull/51) 与 [PR #50](https://github.com/LuigimonSoft/rquery-orm/pull/50)，分别记录事务内外键与重复键错误分类，以及普通本地 INSERT 取消行为的刻画。这不代表所有终结操作或远程事务均已验收。

基线 `f6fa7b6edecd4e07d45ade47b9a496ed6b9e1c2b`：[CI #328](https://github.com/LuigimonSoft/rquery-orm/actions/runs/50886150982) 的 5/5 个任务通过，包括 Linux/macOS/Windows 上的 SQLite、PostgreSQL 16（10 项测试）、SQL Server 2022（11 项测试）及 Sonar。现有回归测试成功不等于完整共同验收。新文档示例尚未编译。参见[证据](docs/sqlite.md#verification-evidence)、[变更日志](CHANGELOG.md)、[示例](examples/usage.rs)和[测试](tests/)。

### 许可证

MIT.

<a name="contributing"></a>

## 如何贡献

请使用仓库的 [Issues](https://github.com/LuigimonSoft/rquery-orm/issues) 和 [Pull Requests](https://github.com/LuigimonSoft/rquery-orm/pulls) 讨论并提出修改建议。准备修改时，请查阅现有[测试](tests/)和 [CI 工作流](.github/workflows/ci.yml)。该工作流包括 Linux、macOS 和 Windows 上的 SQLite 测试，以及针对 PostgreSQL 和 SQL Server 服务的集成测试。请区分现有测试覆盖范围与实际执行的测试；参见 [SQLite 验证证据](docs/sqlite.md#verification-evidence)。
