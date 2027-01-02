use std::marker::PhantomData;
use std::collections::{HashMap, hash_map::Entry};
use std::hash::Hash;
use crate::mapping::{DictionaryKey, DictionaryKeyKind};

use std::sync::Arc;

use crate::db::DatabaseRef;
use crate::mapping::{Entity, FromRowWithPrefix};
use anyhow::Result;
use futures::TryStreamExt;

mod aggregate;
pub use aggregate::AggregateError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderStyle {
    AtP,
    Dollar,
}

/// SQL syntax capabilities, independent of legacy placeholder selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlDialect {
    Mssql,
    Postgres,
    Sqlite,
}

#[derive(Clone, Copy)]
enum ParameterStyle {
    AtP,
    Dollar,
    NumberedQuestion,
}

impl From<PlaceholderStyle> for ParameterStyle {
    fn from(style: PlaceholderStyle) -> Self {
        match style {
            PlaceholderStyle::AtP => Self::AtP,
            PlaceholderStyle::Dollar => Self::Dollar,
        }
    }
}

impl ParameterStyle {
    fn placeholder(self, index: usize) -> String {
        match self {
            Self::AtP => format!("@P{}", index),
            Self::Dollar => format!("${}", index),
            Self::NumberedQuestion => format!("?{}", index),
        }
    }
}

impl SqlDialect {
    fn parameters(self) -> ParameterStyle {
        match self {
            Self::Mssql => ParameterStyle::AtP,
            Self::Postgres => ParameterStyle::Dollar,
            Self::Sqlite => ParameterStyle::NumberedQuestion,
        }
    }
}

impl From<PlaceholderStyle> for SqlDialect {
    fn from(style: PlaceholderStyle) -> Self {
        match style {
            PlaceholderStyle::AtP => Self::Mssql,
            PlaceholderStyle::Dollar => Self::Postgres,
        }
    }
}

/// Validation failures for the checked SQL generation API.
#[derive(Debug, thiserror::Error)]
pub enum QueryBuildError {
    #[error("query limit must be non-negative")]
    NegativeLimit,
    #[error("join type is not supported by the configured SQLite dialect")]
    UnsupportedJoin,
}

/// Errors specific to dual-query validation, without extending legacy enums.
#[derive(Debug, thiserror::Error)]
pub enum DualQueryError {
    #[error("SQLite dual query requires an explicit join")]
    MissingJoin,
    #[error("optional right-side terminal requires a LEFT JOIN")]
    OptionalRightRequiresLeftJoin,
    #[error("optional right-side terminal is currently supported only for SQLite")]
    OptionalRightUnsupported,
    #[error("SQLite query dialect and database backend do not match")]
    BackendMismatch,
    #[error("database reference not set")]
    MissingDatabase,
}

/// SQLite dictionary errors. Key values are deliberately not included.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DictionaryError {
    #[error("dictionary requires exactly one entity key")]
    KeyCount,
    #[error("dictionary key type does not match the terminal")]
    KeyType,
    #[error("dictionary entity key extraction failed")]
    KeyExtraction,
    #[error("duplicate dictionary key")]
    DuplicateKey,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SqlParam {
    I32(i32),
    I64(i64),
    Bool(bool),
    Text(String),
    Uuid(uuid::Uuid),
    Decimal(rust_decimal::Decimal),
    DateTime(chrono::NaiveDateTime),
    Bytes(Vec<u8>),
    Null,
}

pub trait ToParam {
    fn to_param(self) -> SqlParam;
}

impl ToParam for i32 {
    fn to_param(self) -> SqlParam {
        SqlParam::I32(self)
    }
}
impl ToParam for i64 {
    fn to_param(self) -> SqlParam {
        SqlParam::I64(self)
    }
}
impl ToParam for bool {
    fn to_param(self) -> SqlParam {
        SqlParam::Bool(self)
    }
}
impl ToParam for String {
    fn to_param(self) -> SqlParam {
        SqlParam::Text(self)
    }
}
impl<'a> ToParam for &'a str {
    fn to_param(self) -> SqlParam {
        SqlParam::Text(self.to_string())
    }
}
impl ToParam for uuid::Uuid {
    fn to_param(self) -> SqlParam {
        SqlParam::Uuid(self)
    }
}
impl ToParam for rust_decimal::Decimal {
    fn to_param(self) -> SqlParam {
        SqlParam::Decimal(self)
    }
}
impl ToParam for chrono::NaiveDateTime {
    fn to_param(self) -> SqlParam {
        SqlParam::DateTime(self)
    }
}
impl ToParam for Vec<u8> {
    fn to_param(self) -> SqlParam {
        SqlParam::Bytes(self)
    }
}

impl<T: ToParam> ToParam for Option<T> {
    fn to_param(self) -> SqlParam {
        match self {
            Some(v) => v.to_param(),
            None => SqlParam::Null,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    Col(String),
    Param(SqlParam),
    Binary {
        left: Box<Expr>,
        op: &'static str,
        right: Box<Expr>,
    },
    Like {
        left: Box<Expr>,
        right: SqlParam,
    },
    InList {
        left: Box<Expr>,
        list: Vec<SqlParam>,
    },
    Group(Box<Expr>),
}

impl Expr {
    pub fn eq(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "=",
            right: Box::new(rhs),
        }
    }
    pub fn ne(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "<>",
            right: Box::new(rhs),
        }
    }
    pub fn gt(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: ">",
            right: Box::new(rhs),
        }
    }
    pub fn ge(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: ">=",
            right: Box::new(rhs),
        }
    }
    pub fn lt(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "<",
            right: Box::new(rhs),
        }
    }
    pub fn le(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "<=",
            right: Box::new(rhs),
        }
    }
    pub fn and(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "AND",
            right: Box::new(rhs),
        }
    }
    pub fn or(self, rhs: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(self),
            op: "OR",
            right: Box::new(rhs),
        }
    }
    pub fn like(self, pattern: Expr) -> Expr {
        match pattern {
            Expr::Param(p) => Expr::Like {
                left: Box::new(self),
                right: p,
            },
            other => panic!("like expects Expr::Param but received {:?}", other),
        }
    }
    pub fn in_list(self, list: Vec<Expr>) -> Expr {
        let mut ps = Vec::new();
        for e in list {
            match e {
                Expr::Param(p) => ps.push(p),
                other => panic!("in_list expects Expr::Param items but received {:?}", other),
            }
        }
        Expr::InList {
            left: Box::new(self),
            list: ps,
        }
    }
    pub fn group(self) -> Expr {
        Expr::Group(Box::new(self))
    }

    pub fn to_sql_with(&self, style: PlaceholderStyle, params: &mut Vec<SqlParam>) -> String {
        self.render_sql(ParameterStyle::from(style), params)
    }

    fn render_sql(&self, style: ParameterStyle, params: &mut Vec<SqlParam>) -> String {
        match self {
            Expr::Col(c) => c.clone(),
            Expr::Param(p) => {
                params.push(p.clone());
                style.placeholder(params.len())
            }
            Expr::Binary { left, op, right } => {
                let l = left.render_sql(style, params);
                let r = right.render_sql(style, params);
                if *op == "AND" || *op == "OR" {
                    format!("{} {} {}", l, op, r)
                } else {
                    format!("({} {} {})", l, op, r)
                }
            }
            Expr::Like { left, right } => {
                let left = left.render_sql(style, params);
                params.push(right.clone());
                format!("({} LIKE {})", left, style.placeholder(params.len()))
            }
            Expr::InList { left, list } => {
                let left = left.render_sql(style, params);
                let mut phs = Vec::new();
                for p in list {
                    params.push(p.clone());
                    phs.push(style.placeholder(params.len()));
                }
                format!("{} IN ({})", left, phs.join(", "))
            }
            Expr::Group(e) => format!("({})", e.render_sql(style, params)),
        }
    }
}

#[macro_export]
macro_rules! col {
    ($name:expr) => {
        $crate::query::Expr::Col($name.to_string())
    };
}

#[macro_export]
macro_rules! val {
    ($v:expr) => {
        $crate::query::Expr::Param($crate::query::ToParam::to_param($v))
    };
}

// Helper macro for column equality to reduce duplication in on! and condition!
#[macro_export]
macro_rules! __col_eq {
    // Compare two columns
    (($lt:ident :: $lf:ident), ($rt:ident :: $rf:ident)) => {
        $crate::query::Expr::Col(format!("{}.{}", $lt::TABLE, $lt::$lf))
            .eq($crate::query::Expr::Col(format!("{}.{}", $rt::TABLE, $rt::$rf)))
    };
    // Compare column to value
    (($lt:ident :: $lf:ident), $rv:expr) => {
        $crate::query::Expr::Col(format!("{}.{}", $lt::TABLE, $lt::$lf))
            .eq($crate::query::Expr::Param($crate::query::ToParam::to_param($rv)))
    };
}

#[macro_export]
macro_rules! on {
    ($lt:ident :: $lf:ident == $rt:ident :: $rf:ident) => {
        $crate::__col_eq!(($lt :: $lf), ($rt :: $rf))
    };
    ($lt:ident :: $lf:ident == $rv:expr) => {
        $crate::__col_eq!(($lt :: $lf), $rv)
    };
}

#[macro_export]
macro_rules! condition {
    ($l:literal == $rv:expr) => {{
        $crate::query::Expr::Col($l.to_string())
            .eq($crate::query::Expr::Param($crate::query::ToParam::to_param($rv)))
    }};
    ($lt:ident :: $lf:ident == $rt:ident :: $rf:ident) => {
        $crate::__col_eq!(($lt :: $lf), ($rt :: $rf))
    };
    ($lt:ident :: $lf:ident == $rv:expr) => {
        $crate::__col_eq!(($lt :: $lf), $rv)
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    Full,
}

impl JoinType {
    fn to_sql(self) -> &'static str {
        match self {
            JoinType::Inner => "INNER JOIN",
            JoinType::Left => "LEFT JOIN",
            JoinType::Right => "RIGHT JOIN",
            JoinType::Full => "FULL JOIN",
        }
    }
}

pub struct DualQuery<T, U>
where
    T: Entity + FromRowWithPrefix,
    U: Entity + FromRowWithPrefix,
{
    dialect: SqlDialect,
    parameters: ParameterStyle,
    db: Option<Arc<DatabaseRef>>,
    filters: Vec<Expr>,
    order_by: Option<String>,
    top: Option<i64>,
    join: Option<(JoinType, Expr)>,
    _t: PhantomData<T>,
    _u: PhantomData<U>,
}

impl<T, U> DualQuery<T, U>
where
    T: Entity + FromRowWithPrefix,
    U: Entity + FromRowWithPrefix,
{
    pub fn new(style: PlaceholderStyle) -> Self {
        Self::with_dialect(style.into())
    }

    pub fn with_dialect(dialect: SqlDialect) -> Self {
        Self {
            dialect,
            parameters: dialect.parameters(),
            db: None,
            filters: Vec::new(),
            order_by: None,
            top: None,
            join: None,
            _t: PhantomData,
            _u: PhantomData,
        }
    }

    pub fn with_db(mut self, db: Arc<DatabaseRef>) -> Self {
        self.db = Some(db);
        self
    }

    pub fn Join(mut self, join_type: JoinType, on_expr: Expr) -> Self {
        self.join = Some((join_type, on_expr));
        self
    }

    pub fn Where(mut self, expr: Expr) -> Self {
        self.filters.push(expr);
        self
    }

    pub fn OrderBy(mut self, ob: &str) -> Self {
        self.order_by = Some(ob.to_string());
        self
    }

    pub fn Top(mut self, n: i64) -> Self {
        self.top = Some(n);
        self
    }

    /// Checked SQL generation; legacy to_sql remains infallible.
    pub fn try_to_sql(&self) -> Result<(String, Vec<SqlParam>)> {
        if self.dialect == SqlDialect::Sqlite {
            if self.top.is_some_and(|limit| limit < 0) {
                return Err(QueryBuildError::NegativeLimit.into());
            }
            match self.join.as_ref().map(|(kind, _)| *kind) {
                None => return Err(DualQueryError::MissingJoin.into()),
                Some(JoinType::Right | JoinType::Full) => return Err(QueryBuildError::UnsupportedJoin.into()),
                _ => {}
            }
        }
        Ok(self.to_sql())
    }

    pub fn to_sql(&self) -> (String, Vec<SqlParam>) {
        self.render_sql(false)
    }

    fn render_sql(&self, optional_right: bool) -> (String, Vec<SqlParam>) {
        let mut params = Vec::new();
        let tname = T::table().name;
        let uname = U::table().name;
        let mut cols = Vec::new();
        for c in T::table().columns {
            if self.dialect == SqlDialect::Sqlite && c.ignore
                && !T::table().keys.iter().any(|key| key.column == c.name) {
                continue;
            }
            cols.push(format!("{}.{} AS t_{}", tname, c.name, c.name));
        }
        for c in U::table().columns {
            if self.dialect == SqlDialect::Sqlite && c.ignore
                && !U::table().keys.iter().any(|key| key.column == c.name) {
                continue;
            }
            cols.push(format!("{}.{} AS u_{}", uname, c.name, c.name));
        }
        // The constant belongs to the right operand of the outer join.
        // It is NULL only for a genuinely unmatched row, even with nullable keys.
        if optional_right {
            cols.push("__rquery_presence.marker AS __rquery_right_present".into());
        }
        let mut sql = String::new();
        match self.dialect {
            SqlDialect::Mssql => {
                if let Some(n) = self.top {
                    sql.push_str(&format!("SELECT TOP({}) {} FROM {}", n, cols.join(", "), tname));
                } else {
                    sql.push_str(&format!("SELECT {} FROM {}", cols.join(", "), tname));
                }
            }
            SqlDialect::Postgres | SqlDialect::Sqlite => {
                sql.push_str(&format!("SELECT {} FROM {}", cols.join(", "), tname));
            }
        }
        if let Some((jt, on)) = &self.join {
            sql.push(' ');
            sql.push_str(jt.to_sql());
            sql.push(' ');
            if optional_right {
                sql.push_str(&format!("({} CROSS JOIN (SELECT 1 AS marker) AS __rquery_presence)", uname));
            } else {
                sql.push_str(uname);
            }
            sql.push_str(" ON ");
            sql.push_str(&on.render_sql(self.parameters, &mut params));
        }
        if !self.filters.is_empty() {
            let mut it = self.filters.iter();
            if let Some(first) = it.next() {
                sql.push_str(" WHERE ");
                sql.push_str(&first.render_sql(self.parameters, &mut params));
                for f in it {
                    sql.push_str(" AND ");
                    sql.push_str(&f.render_sql(self.parameters, &mut params));
                }
            }
        }
        if let Some(ob) = &self.order_by {
            sql.push_str(" ORDER BY ");
            sql.push_str(ob);
        }
        if let Some(n) = self.top {
            if self.dialect != SqlDialect::Mssql {
                sql.push_str(&format!(" LIMIT {}", n));
            }
        }
        (sql, params)
    }

    fn sqlite_mapping_enabled() -> Result<()> {
        if !T::supports_sqlite_prefix() || !U::supports_sqlite_prefix() {
            return Err(crate::SqliteQueryError::MappingNotEnabled.into());
        }
        Ok(())
    }

    /// SQLite-only optional-right terminal for LEFT JOIN. A missing right
    /// entity is None; malformed present rows are errors.
    pub async fn to_list_optional_right_async(self) -> Result<Vec<(T, Option<U>)>> {
        if self.dialect != SqlDialect::Sqlite {
            return Err(DualQueryError::OptionalRightUnsupported.into());
        }
        self.try_to_sql()?;
        if !matches!(self.join.as_ref(), Some((JoinType::Left, _))) {
            return Err(DualQueryError::OptionalRightRequiresLeftJoin.into());
        }
        let db = self.db.as_ref().ok_or_else(|| DualQueryError::MissingDatabase)?;
        let DatabaseRef::Sqlite(conn) = db.as_ref() else {
            return Err(DualQueryError::BackendMismatch.into());
        };
        Self::sqlite_mapping_enabled()?;
        if U::table().keys.is_empty() {
            return Err(crate::SqliteMappingError::MissingEntityKey { table: U::table().name }.into());
        }
        let (sql, params) = self.render_sql(true);
        let rows = conn.query_rows(sql, params).await?;
        rows.iter().map(|row| {
            let row = crate::SqliteRow::from_owned(row);
            let left = T::from_row_sqlite_with(&row, "t")?;
            let right = if row.get::<Option<i32>>("__rquery_right_present")?.is_some() {
                row.validate_present_key(U::table(), "u")?;
                Some(U::from_row_sqlite_with(&row, "u")?)
            } else {
                None
            };
            Ok((left, right))
        }).collect()
    }

    pub async fn to_list_async(self) -> Result<Vec<(T, U)>> {
        let (sql, params) = self.try_to_sql()?;
        let db = self.db.as_ref().ok_or_else(|| DualQueryError::MissingDatabase)?;
        if (self.dialect == SqlDialect::Sqlite) != matches!(db.as_ref(), DatabaseRef::Sqlite(_)) {
            return Err(DualQueryError::BackendMismatch.into());
        }
        match db.as_ref() {
            DatabaseRef::Sqlite(conn) => {
                Self::sqlite_mapping_enabled()?;
                let rows = conn.query_rows(sql, params).await?;
                rows.iter().map(|row| {
                    let row = crate::SqliteRow::from_owned(row);
                    Ok((T::from_row_sqlite_with(&row, "t")?,
                        U::from_row_sqlite_with(&row, "u")?))
                }).collect()
            },
            DatabaseRef::Mssql(conn) => {
                let mut guard = conn.lock().await;
                let mut boxed: Vec<Box<dyn tiberius::ToSql + Send + Sync>> = Vec::new();
                for p in &params {
                    let b: Box<dyn tiberius::ToSql + Send + Sync> = match p {
                        SqlParam::I32(v) => Box::new(*v),
                        SqlParam::I64(v) => Box::new(*v),
                        SqlParam::Bool(v) => Box::new(*v),
                        SqlParam::Text(v) => Box::new(v.clone()),
                        SqlParam::Uuid(v) => Box::new(*v),
                        SqlParam::Decimal(v) => Box::new(v.to_string()),
                        SqlParam::DateTime(v) => Box::new(*v),
                        SqlParam::Bytes(v) => Box::new(v.clone()),
                        SqlParam::Null => Box::new(Option::<i32>::None),
                    };
                    boxed.push(b);
                }
                let refs: Vec<&dyn tiberius::ToSql> =
                    boxed.iter().map(|b| &**b as &dyn tiberius::ToSql).collect();
                let mut stream = guard.query(&sql, &refs[..]).await?;
                let mut out = Vec::new();
                while let Some(item) = stream.try_next().await? {
                    if let Some(row) = item.into_row() {
                        let left = T::from_row_ms_with(&row, "t")?;
                        let right = U::from_row_ms_with(&row, "u")?;
                        out.push((left, right));
                    }
                }
                Ok(out)
            }
            DatabaseRef::Postgres(pg) => {
                let mut boxed: Vec<Box<dyn tokio_postgres::types::ToSql + Send + Sync>> =
                    Vec::new();
                for p in &params {
                    let b: Box<dyn tokio_postgres::types::ToSql + Send + Sync> = match p {
                        SqlParam::I32(v) => Box::new(*v),
                        SqlParam::I64(v) => Box::new(*v),
                        SqlParam::Bool(v) => Box::new(*v),
                        SqlParam::Text(v) => Box::new(v.clone()),
                        SqlParam::Uuid(v) => Box::new(*v),
                        SqlParam::Decimal(v) => Box::new(v.to_string()),
                        SqlParam::DateTime(v) => Box::new(*v),
                        SqlParam::Bytes(v) => Box::new(v.clone()),
                        SqlParam::Null => Box::new(Option::<i32>::None),
                    };
                    boxed.push(b);
                }
                let refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
                    boxed.iter().map(|b| &**b as _).collect();
                let rows = pg.query(&sql, &refs[..]).await?;
                let mut out = Vec::new();
                for row in rows {
                    let left = T::from_row_pg_with(&row, "t")?;
                    let right = U::from_row_pg_with(&row, "u")?;
                    out.push((left, right));
                }
                Ok(out)
            }
        }
    }
}

/// A typed mapped-column descriptor for a base entity. The checked query
/// methods validate its name against the entity metadata before accepting it.
pub struct OrderColumn<T> {
    column: &'static str,
    _t: PhantomData<fn() -> T>,
}

impl<T> Copy for OrderColumn<T> {}
impl<T> Clone for OrderColumn<T> {
    fn clone(&self) -> Self { *self }
}

impl<T> OrderColumn<T> {
    /// Derive bridge only; this does not establish metadata eligibility.
    #[doc(hidden)]
    pub const fn __from_mapped_name(column: &'static str) -> Self {
        Self { column, _t: PhantomData }
    }
}

/// Opt-in typed field accessors generated by the Entity derive.
pub trait OrderColumns: Entity {
    type Columns;
    fn columns() -> Self::Columns;
}

mod order_sealed {
    pub trait Sealed<T> {}
    impl<T> Sealed<T> for super::OrderColumn<T> {}
    impl<T, const N: usize> Sealed<T> for [super::OrderColumn<T>; N] {}
}

/// One typed column or a fixed same-entity array, in caller order.
/// Other input forms cannot implement this sealed trait.
pub trait IntoOrderColumns<T>: order_sealed::Sealed<T> {
    #[doc(hidden)]
    fn into_order_columns(self) -> Vec<OrderColumn<T>>;
}

impl<T> IntoOrderColumns<T> for OrderColumn<T> {
    fn into_order_columns(self) -> Vec<OrderColumn<T>> { vec![self] }
}

impl<T, const N: usize> IntoOrderColumns<T> for [OrderColumn<T>; N] {
    fn into_order_columns(self) -> Vec<OrderColumn<T>> { self.into_iter().collect() }
}

/// Typed ordering metadata errors. These do not contain field values.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TypedOrderError {
    #[error("typed order group cannot be empty")]
    EmptyOrderGroup,
    #[error("typed secondary ordering requires a typed primary order")]
    MissingTypedOrder,
    #[error("typed ordering requires the canonical base table")]
    TableMismatch,
    #[error("typed order identifier is not supported")]
    UnsupportedIdentifier,
    #[error("typed order column does not exist in entity metadata")]
    UnknownColumn,
    #[error("typed order column is ambiguous in entity metadata")]
    AmbiguousColumn,
    #[error("typed order column is ignored")]
    IgnoredColumn,
    #[error("typed order column is duplicated")]
    DuplicateColumn,
}

#[derive(Clone, Copy)]
enum TypedDirection { Asc, Desc }

impl TypedDirection {
    fn sql(self) -> &'static str {
        match self { Self::Asc => "ASC", Self::Desc => "DESC" }
    }
}

#[derive(Clone, Copy)]
struct TypedOrderClause {
    column: &'static str,
    direction: TypedDirection,
}

fn supported_order_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(first) if first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Construct a fixed array of same-entity typed descriptors. The borrow probe
/// is never invoked; it checks ordinary Rust field identity and visibility.
#[macro_export]
macro_rules! order_columns {
    ($entity:ident, $($field:ident),+ $(,)?) => {{
        let _ = |entity: &$entity| { $(let _ = &entity.$field;)+ };
        let columns = <$entity as $crate::query::OrderColumns>::columns();
        [$(columns.$field),+]
    }};
}

struct JoinClause {
    join_type: JoinType,
    table: String,
    on: Expr,
}

#[allow(non_snake_case)]
pub struct Query<T>
where
    T: Entity + crate::mapping::FromRowNamed,
{
    table: String,
    dialect: SqlDialect,
    parameters: ParameterStyle,
    db: Option<Arc<DatabaseRef>>,
    joins: Vec<JoinClause>,
    filters: Vec<Expr>,
    order_by: Option<String>,
    typed_order: Vec<TypedOrderClause>,
    top: Option<i64>,
    _t: PhantomData<T>,
}

#[allow(non_snake_case)]
impl<T> Query<T>
where
    T: Entity + crate::mapping::FromRowNamed,
{
    pub fn new(table: &str, style: PlaceholderStyle) -> Self {
        Self::with_dialect(table, style.into())
    }

    pub fn with_dialect(table: &str, dialect: SqlDialect) -> Self {
        Self {
            table: table.to_string(),
            dialect,
            parameters: dialect.parameters(),
            db: None,
            joins: Vec::new(),
            filters: Vec::new(),
            order_by: None,
            typed_order: Vec::new(),
            top: None,
            _t: PhantomData,
        }
    }

    pub fn with_db(mut self, db: Arc<DatabaseRef>) -> Self {
        self.db = Some(db);
        self
    }

    pub fn Where(mut self, expr: Expr) -> Self {
        self.filters.push(expr);
        self
    }

    pub fn Join(mut self, join_type: JoinType, table: &str, on_expr: Expr) -> Self {
        self.joins.push(JoinClause {
            join_type,
            table: table.to_string(),
            on: on_expr,
        });
        self
    }

    pub fn OrderBy(mut self, ob: &str) -> Self {
        self.order_by = Some(ob.to_string());
        self.typed_order.clear();
        self
    }

    /// Replace any previous order with an ascending typed group.
    /// Base-entity ordering only; raw join combinations are not certified.
    pub fn OrderByAsc<C: IntoOrderColumns<T>>(self, columns: C) -> std::result::Result<Self, TypedOrderError> {
        self.set_typed_order(columns, TypedDirection::Asc, false)
    }

    /// Replace any previous order with a descending typed group.
    pub fn OrderByDesc<C: IntoOrderColumns<T>>(self, columns: C) -> std::result::Result<Self, TypedOrderError> {
        self.set_typed_order(columns, TypedDirection::Desc, false)
    }

    /// Append an ascending group to an existing typed primary order.
    pub fn ThenByAsc<C: IntoOrderColumns<T>>(self, columns: C) -> std::result::Result<Self, TypedOrderError> {
        self.set_typed_order(columns, TypedDirection::Asc, true)
    }

    /// Append a descending group to an existing typed primary order.
    pub fn ThenByDesc<C: IntoOrderColumns<T>>(self, columns: C) -> std::result::Result<Self, TypedOrderError> {
        self.set_typed_order(columns, TypedDirection::Desc, true)
    }

    fn set_typed_order<C: IntoOrderColumns<T>>(
        mut self, columns: C, direction: TypedDirection, append: bool,
    ) -> std::result::Result<Self, TypedOrderError> {
        let columns = columns.into_order_columns();
        if columns.is_empty() { return Err(TypedOrderError::EmptyOrderGroup); }
        if append && self.typed_order.is_empty() {
            return Err(TypedOrderError::MissingTypedOrder);
        }
        let table = T::table();
        if self.table != table.name { return Err(TypedOrderError::TableMismatch); }
        if !supported_order_identifier(table.name) {
            return Err(TypedOrderError::UnsupportedIdentifier);
        }
        // Stage all validated terms before replacing or appending builder state.
        let mut next = if append { self.typed_order.clone() } else { Vec::new() };
        for descriptor in columns {
            let name = descriptor.column;
            if !supported_order_identifier(name) {
                return Err(TypedOrderError::UnsupportedIdentifier);
            }
            let Some(column) = table.columns.iter().find(|column| column.name == name) else {
                return Err(TypedOrderError::UnknownColumn);
            };
            if table.columns.iter().filter(|c| c.name.eq_ignore_ascii_case(name)).count() != 1 {
                return Err(TypedOrderError::AmbiguousColumn);
            }
            if column.ignore { return Err(TypedOrderError::IgnoredColumn); }
            if next.iter().any(|term| term.column.eq_ignore_ascii_case(name)) {
                return Err(TypedOrderError::DuplicateColumn);
            }
            next.push(TypedOrderClause { column: name, direction });
        }
        self.order_by = None;
        self.typed_order = next;
        Ok(self)
    }

    pub fn Top(mut self, n: i64) -> Self {
        self.top = Some(n);
        self
    }

    /// Generate SQL after validating dialect capabilities.
    pub fn try_to_sql(&self) -> Result<(String, Vec<SqlParam>)> {
        if self.top.is_some_and(|limit| limit < 0) {
            return Err(QueryBuildError::NegativeLimit.into());
        }
        if self.dialect == SqlDialect::Sqlite
            && self.joins.iter().any(|join| matches!(join.join_type, JoinType::Right | JoinType::Full))
        {
            return Err(QueryBuildError::UnsupportedJoin.into());
        }
        Ok(self.render_sql())
    }

    /// Legacy infallible API. Use try_to_sql for validated queries.
    pub fn to_sql(&self) -> (String, Vec<SqlParam>) {
        self.render_sql()
    }

    fn render_sql(&self) -> (String, Vec<SqlParam>) {
        self.render_sql_selection("*")
    }

    fn render_sql_selection(&self, selection: &str) -> (String, Vec<SqlParam>) {
        let mut params = Vec::new();
        let mut sql = String::new();
        match self.dialect {
            SqlDialect::Mssql => {
                if let Some(n) = self.top {
                    sql.push_str(&format!("SELECT TOP({}) {} FROM {}", n, selection, self.table));
                } else {
                    sql.push_str(&format!("SELECT {} FROM {}", selection, self.table));
                }
            }
            SqlDialect::Postgres | SqlDialect::Sqlite => {
                sql.push_str(&format!("SELECT {} FROM {}", selection, self.table));
            }
        }
        for j in &self.joins {
            sql.push(' ');
            sql.push_str(j.join_type.to_sql());
            sql.push(' ');
            sql.push_str(&j.table);
            sql.push_str(" ON ");
            sql.push_str(&j.on.render_sql(self.parameters, &mut params));
        }
        if !self.filters.is_empty() {
            let mut it = self.filters.iter();
            if let Some(first) = it.next() {
                sql.push_str(" WHERE ");
                sql.push_str(&first.render_sql(self.parameters, &mut params));
                for f in it {
                    sql.push_str(" AND ");
                    sql.push_str(&f.render_sql(self.parameters, &mut params));
                }
            }
        }
        if let Some(ob) = &self.order_by {
            sql.push_str(" ORDER BY ");
            sql.push_str(ob);
        } else if !self.typed_order.is_empty() {
            sql.push_str(" ORDER BY ");
            for (index, term) in self.typed_order.iter().enumerate() {
                if index != 0 { sql.push_str(", "); }
                sql.push_str(&format!("{}.{} {}", self.table, term.column, term.direction.sql()));
            }
        }
        if let Some(n) = self.top {
            if self.dialect != SqlDialect::Mssql {
                sql.push_str(&format!(" LIMIT {}", n));
            }
        }
        (sql, params)
    }

    pub async fn to_list_async(self) -> Result<Vec<T>> {
        // Validate SQLite syntax before looking up the connection.
        let (sql, params) = if self.dialect == SqlDialect::Sqlite {
            self.try_to_sql()?
        } else {
            self.to_sql()
        };
        let db = self.db.clone().ok_or_else(|| anyhow::anyhow!("database reference not set"))?;
        if (self.dialect == SqlDialect::Sqlite) != matches!(db.as_ref(), DatabaseRef::Sqlite(_)) {
            anyhow::bail!("SQLite query dialect and database backend do not match");
        }
        if matches!(db.as_ref(), DatabaseRef::Sqlite(_)) && !T::supports_sqlite() {
            return Err(crate::SqliteQueryError::MappingNotEnabled.into());
        }
        Self::execute_rows(db.as_ref(), sql, params,
            |row| T::from_row_sqlite(&crate::SqliteRow::from_owned(row)),
            T::from_row_ms, T::from_row_pg).await
    }

    // Shared private driver dispatch; existing entity mapping remains unchanged.
    async fn execute_rows<U>(
        db: &DatabaseRef, sql: String, params: Vec<SqlParam>,
        map_sqlite: impl Fn(&crate::sqlite_mapping::OwnedSqliteRow) -> Result<U>,
        map_ms: impl Fn(&tiberius::Row) -> Result<U>,
        map_pg: impl Fn(&tokio_postgres::Row) -> Result<U>,
    ) -> Result<Vec<U>> {
        match db {
            DatabaseRef::Sqlite(conn) => {
                let rows = conn.query_rows(sql, params).await?;
                rows.iter().map(map_sqlite).collect()
            }
            DatabaseRef::Mssql(conn) => {
                let mut guard = conn.lock().await;
                let mut boxed: Vec<Box<dyn tiberius::ToSql + Send + Sync>> = Vec::new();
                for p in &params {
                    let b: Box<dyn tiberius::ToSql + Send + Sync> = match p {
                        SqlParam::I32(v) => Box::new(*v),
                        SqlParam::I64(v) => Box::new(*v),
                        SqlParam::Bool(v) => Box::new(*v),
                        SqlParam::Text(v) => Box::new(v.clone()),
                        SqlParam::Uuid(v) => Box::new(*v),
                        SqlParam::Decimal(v) => Box::new(v.to_string()),
                        SqlParam::DateTime(v) => Box::new(*v),
                        SqlParam::Bytes(v) => Box::new(v.clone()),
                        SqlParam::Null => Box::new(Option::<i32>::None),
                    };
                    boxed.push(b);
                }
                let refs: Vec<&dyn tiberius::ToSql> =
                    boxed.iter().map(|b| &**b as &dyn tiberius::ToSql).collect();
                let mut stream = guard.query(&sql, &refs[..]).await?;
                let mut out = Vec::new();
                while let Some(item) = stream.try_next().await? {
                    if let Some(row) = item.into_row() {
                        out.push(map_ms(&row)?);
                    }
                }
                Ok(out)
            }
            DatabaseRef::Postgres(pg) => {
                let mut boxed: Vec<Box<dyn tokio_postgres::types::ToSql + Send + Sync>> =
                    Vec::new();
                for p in &params {
                    let b: Box<dyn tokio_postgres::types::ToSql + Send + Sync> = match p {
                        SqlParam::I32(v) => Box::new(*v),
                        SqlParam::I64(v) => Box::new(*v),
                        SqlParam::Bool(v) => Box::new(*v),
                        SqlParam::Text(v) => Box::new(v.clone()),
                        SqlParam::Uuid(v) => Box::new(*v),
                        SqlParam::Decimal(v) => Box::new(v.to_string()),
                        SqlParam::DateTime(v) => Box::new(*v),
                        SqlParam::Bytes(v) => Box::new(v.clone()),
                        SqlParam::Null => Box::new(Option::<i32>::None),
                    };
                    boxed.push(b);
                }
                let refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
                    boxed.iter().map(|b| &**b as _).collect();
                let rows = pg.query(&sql, &refs[..]).await?;
                let mut out = Vec::new();
                for row in rows {
                    out.push(map_pg(&row)?);
                }
                Ok(out)
            }
        }
    }

    /// Return at most one row. SQLite preserves a zero limit and rejects
    /// negative limits; server dialects retain the historical TOP(1) override.
    pub async fn to_single_async(self) -> Result<Option<T>> {
        let limit = match (self.dialect, self.top) {
            (SqlDialect::Sqlite, Some(limit)) => limit.min(1),
            _ => 1,
        };
        let mut list = self.Top(limit).to_list_async().await?;
        Ok(list.pop())
    }

    async fn sqlite_dictionary<K: Eq + Hash>(
        self, kind: DictionaryKeyKind, extract: impl Fn(DictionaryKey) -> Option<K>,
    ) -> Result<HashMap<K, T>> {
        // Preserve the server terminals' historical unimplemented behavior.
        if self.dialect != SqlDialect::Sqlite {
            unimplemented!("execution not implemented");
        }
        // Validate even when LIMIT 0 would return no rows.
        self.try_to_sql()?;
        if !T::supports_sqlite() {
            return Err(crate::SqliteQueryError::MappingNotEnabled.into());
        }
        if T::table().keys.len() != 1 {
            return Err(DictionaryError::KeyCount.into());
        }
        if T::sqlite_dictionary_key_kind() != Some(kind) {
            return Err(DictionaryError::KeyType.into());
        }
        let rows = self.to_list_async().await?;
        let mut result = HashMap::with_capacity(rows.len());
        for entity in rows {
            let key = entity.sqlite_dictionary_key().and_then(&extract)
                .ok_or(DictionaryError::KeyExtraction)?;
            match result.entry(key) {
                Entry::Vacant(entry) => { entry.insert(entity); }
                Entry::Occupied(_) => return Err(DictionaryError::DuplicateKey.into()),
            }
        }
        Ok(result)
    }

    pub async fn ToDictionaryKeyIntAsync(
        self,
    ) -> anyhow::Result<std::collections::HashMap<i32, T>> {
        self.sqlite_dictionary(DictionaryKeyKind::Int, |key| match key {
            DictionaryKey::Int(value) => Some(value),
            _ => None,
        }).await
    }

    pub async fn ToDictionaryKeyGuidAsync(
        self,
    ) -> anyhow::Result<std::collections::HashMap<uuid::Uuid, T>> {
        self.sqlite_dictionary(DictionaryKeyKind::Guid, |key| match key {
            DictionaryKey::Guid(value) => Some(value),
            _ => None,
        }).await
    }

    pub async fn ToDictionaryKeyStringAsync(
        self,
    ) -> anyhow::Result<std::collections::HashMap<String, T>> {
        self.sqlite_dictionary(DictionaryKeyKind::String, |key| match key {
            DictionaryKey::String(value) => Some(value),
            _ => None,
        }).await
    }
}

mod projection;
pub use projection::{Projection, ProjectedQuery, ProjectionError, ProjectionRow, ProjectionScalar};
