//! Scalar cardinality terminals. Existing entity materializers are not invoked.
//! Top(0) validates the plan, configured backend and SQLite opt-in, then returns
//! without I/O; it is not a live connection check. Native scalar checks concern
//! exactly the returned row/column and its type, not general result-set metadata.
use super::*;
use crate::sqlite_mapping::{OwnedSqliteRow, OwnedSqliteValue};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AggregateError {
    #[error("aggregate limit must be non-negative")] NegativeLimit,
    #[error("aggregate requires the canonical base table")] TableMismatch,
    #[error("aggregate table identifier is not supported")] UnsupportedIdentifier,
    #[error("aggregate does not support joins")] UnsupportedJoin,
    #[error("aggregate does not support raw order")] RawOrderUnsupported,
    #[error("aggregate database reference not set")] MissingDatabase,
    #[error("aggregate dialect and database backend do not match")] BackendMismatch,
    #[error("aggregate base entity does not enable SQLite mapping")] MappingNotEnabled,
    #[error("aggregate requires exactly one scalar row and column")] ScalarShape,
    #[error("aggregate scalar is NULL")] UnexpectedNull,
    #[error("aggregate scalar has an incompatible type")] TypeMismatch,
    #[error("aggregate count is negative")] NegativeCount,
    #[error("aggregate scalar could not be read")] NativeRead,
}

type AggregateResult<T> = std::result::Result<T, AggregateError>;
#[derive(Clone, Copy)]
enum Kind { Count, Any }
#[derive(Debug, PartialEq, Eq)]
enum Scalar { Count(i64), Any(bool) }
impl Kind {
    fn empty(self) -> Scalar {
        match self { Self::Count => Scalar::Count(0), Self::Any => Scalar::Any(false) }
    }
    fn count(value: i64) -> AggregateResult<Scalar> {
        if value < 0 { return Err(AggregateError::NegativeCount); }
        Ok(Scalar::Count(value))
    }
}

impl<T: Entity + crate::mapping::FromRowNamed> Query<T> {
    /// Count matching rows, capped by a configured Top. No entity is decoded.
    #[allow(non_snake_case)]
    pub async fn CountAsync(self) -> std::result::Result<i64, AggregateError> {
        match self.aggregate(Kind::Count).await? {
            Scalar::Count(value) => Ok(value),
            Scalar::Any(_) => Err(AggregateError::TypeMismatch),
        }
    }
    /// Test existence of matching rows without materializing an entity.
    #[allow(non_snake_case)]
    pub async fn AnyAsync(self) -> std::result::Result<bool, AggregateError> {
        match self.aggregate(Kind::Any).await? {
            Scalar::Any(value) => Ok(value),
            Scalar::Count(_) => Err(AggregateError::TypeMismatch),
        }
    }
    // The order of these checks is observable even for Top(0).
    fn aggregate_plan(&self, kind: Kind) -> AggregateResult<Option<(String, Vec<SqlParam>)>> {
        if self.top.is_some_and(|n| n < 0) { return Err(AggregateError::NegativeLimit); }
        if self.table != T::table().name { return Err(AggregateError::TableMismatch); }
        if !supported_order_identifier(&self.table) { return Err(AggregateError::UnsupportedIdentifier); }
        if !self.joins.is_empty() { return Err(AggregateError::UnsupportedJoin); }
        if self.order_by.is_some() { return Err(AggregateError::RawOrderUnsupported); }
        if self.top == Some(0) { return Ok(None); }
        let mut params = Vec::new();
        let mut from = format!(" FROM {}", self.table);
        for (index, filter) in self.filters.iter().enumerate() {
            from.push_str(if index == 0 { " WHERE " } else { " AND " });
            from.push_str(&filter.render_sql(self.parameters, &mut params));
        }
        let sql = match kind {
            Kind::Count => {
                let counter = if self.dialect == SqlDialect::Mssql { "COUNT_BIG(*)" } else { "COUNT(*)" };
                match (self.dialect, self.top) {
                    (SqlDialect::Mssql, Some(n)) => format!("SELECT {counter} AS rq_scalar FROM (SELECT TOP({n}) 1 AS rq_one{from}) AS rq_limited"),
                    (_, Some(n)) => format!("SELECT {counter} AS rq_scalar FROM (SELECT 1 AS rq_one{from} LIMIT {n}) AS rq_limited"),
                    (_, None) => format!("SELECT {counter} AS rq_scalar{from}"),
                }
            }
            Kind::Any => match self.dialect {
                SqlDialect::Mssql => format!("SELECT CAST(CASE WHEN EXISTS(SELECT 1{from}) THEN 1 ELSE 0 END AS bit) AS rq_scalar"),
                _ => format!("SELECT EXISTS(SELECT 1{from}) AS rq_scalar"),
            },
        };
        Ok(Some((sql, params)))
    }
    async fn aggregate(self, kind: Kind) -> AggregateResult<Scalar> {
        let plan = self.aggregate_plan(kind)?;
        let db = self.db.as_ref().ok_or(AggregateError::MissingDatabase)?;
        match (self.dialect, db.as_ref()) {
            (SqlDialect::Sqlite, DatabaseRef::Sqlite(_)) => {
                if !T::supports_sqlite() { return Err(AggregateError::MappingNotEnabled); }
            }
            (SqlDialect::Mssql, DatabaseRef::Mssql(_))
            | (SqlDialect::Postgres, DatabaseRef::Postgres(_)) => {}
            _ => return Err(AggregateError::BackendMismatch),
        }
        let Some((sql, params)) = plan else { return Ok(kind.empty()); };
        execute_scalar(db.as_ref(), sql, params, kind).await
    }
}

fn only_row<T>(rows: &[T]) -> AggregateResult<&T> {
    match rows { [row] => Ok(row), _ => Err(AggregateError::ScalarShape) }
}

fn decode_sqlite(row: &OwnedSqliteRow, kind: Kind) -> AggregateResult<Scalar> {
    if row.columns.len() != 1 || row.columns[0] != "rq_scalar" { return Err(AggregateError::ScalarShape); }
    match (kind, only_row(&row.values)?) {
        (_, OwnedSqliteValue::Null) => Err(AggregateError::UnexpectedNull),
        (Kind::Count, OwnedSqliteValue::Integer(value)) => Kind::count(*value),
        (Kind::Any, OwnedSqliteValue::Integer(0)) => Ok(Scalar::Any(false)),
        (Kind::Any, OwnedSqliteValue::Integer(1)) => Ok(Scalar::Any(true)),
        _ => Err(AggregateError::TypeMismatch),
    }
}

fn decode_pg(row: &tokio_postgres::Row, kind: Kind) -> AggregateResult<Scalar> {
    use tokio_postgres::types::Type;
    let column = only_row(row.columns())?;
    if column.name() != "rq_scalar" { return Err(AggregateError::ScalarShape); }
    match kind {
        Kind::Count if column.type_() == &Type::INT8 => {
            let value = row.try_get::<usize, Option<i64>>(0).map_err(|_| AggregateError::NativeRead)?;
            Kind::count(value.ok_or(AggregateError::UnexpectedNull)?)
        }
        Kind::Any if column.type_() == &Type::BOOL => {
            let value = row.try_get::<usize, Option<bool>>(0).map_err(|_| AggregateError::NativeRead)?;
            Ok(Scalar::Any(value.ok_or(AggregateError::UnexpectedNull)?))
        }
        _ => Err(AggregateError::TypeMismatch),
    }
}

fn ms_read_error(error: tiberius::error::Error) -> AggregateError {
    match error {
        tiberius::error::Error::Conversion(_) => AggregateError::TypeMismatch,
        _ => AggregateError::NativeRead,
    }
}
fn decode_ms(row: &tiberius::Row, kind: Kind) -> AggregateResult<Scalar> {
    use tiberius::ColumnType;
    let column = only_row(row.columns())?;
    if column.name() != "rq_scalar" { return Err(AggregateError::ScalarShape); }
    // Tiberius can collapse an incompatible typed NULL during FromSql conversion.
    // Check the native column type before reading, including for NULL values.
    match (kind, column.column_type()) {
        (Kind::Count, ColumnType::Int8) | (Kind::Any, ColumnType::Bit | ColumnType::Bitn) => {}
        _ => return Err(AggregateError::TypeMismatch),
    }
    match kind {
        Kind::Count => Kind::count(row.try_get::<i64, _>(0usize).map_err(ms_read_error)?
            .ok_or(AggregateError::UnexpectedNull)?),
        Kind::Any => Ok(Scalar::Any(row.try_get::<bool, _>(0usize).map_err(ms_read_error)?
            .ok_or(AggregateError::UnexpectedNull)?)),
    }
}

// Preserve the existing native driver's binding representations.
macro_rules! native_parameter {
    ($param:expr) => { match $param {
        SqlParam::I32(v) => Box::new(v),
        SqlParam::I64(v) => Box::new(v),
        SqlParam::Bool(v) => Box::new(v),
        SqlParam::Text(v) => Box::new(v),
        SqlParam::Uuid(v) => Box::new(v),
        SqlParam::Decimal(v) => Box::new(v.to_string()),
        SqlParam::DateTime(v) => Box::new(v),
        SqlParam::Bytes(v) => Box::new(v),
        SqlParam::Null => Box::new(Option::<i32>::None),
    } };
}
fn pg_parameter(param: SqlParam) -> Box<dyn tokio_postgres::types::ToSql + Send + Sync> {
    native_parameter!(param)
}
fn ms_parameter(param: SqlParam) -> Box<dyn tiberius::ToSql + Send + Sync> {
    native_parameter!(param)
}
async fn execute_scalar(db: &DatabaseRef, sql: String, params: Vec<SqlParam>, kind: Kind) -> AggregateResult<Scalar> {
    match db {
        DatabaseRef::Sqlite(conn) => {
            let rows = conn.query_rows(sql, params).await.map_err(|_| AggregateError::NativeRead)?;
            decode_sqlite(only_row(&rows)?, kind)
        }
        DatabaseRef::Postgres(pg) => {
            let boxed: Vec<_> = params.into_iter().map(pg_parameter).collect();
            let refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = boxed.iter().map(|b| &**b as _).collect();
            let rows = pg.query(&sql, &refs).await.map_err(|_| AggregateError::NativeRead)?;
            decode_pg(only_row(&rows)?, kind)
        }
        DatabaseRef::Mssql(conn) => {
            let mut guard = conn.lock().await;
            let boxed: Vec<_> = params.into_iter().map(ms_parameter).collect();
            let refs: Vec<&dyn tiberius::ToSql> = boxed.iter().map(|b| &**b as &dyn tiberius::ToSql).collect();
            let mut stream = guard.query(&sql, &refs).await.map_err(|_| AggregateError::NativeRead)?;
            let mut result = None;
            let mut multiple = false;
            while let Some(item) = stream.try_next().await.map_err(|_| AggregateError::NativeRead)? {
                if let Some(row) = item.into_row() {
                    if result.is_some() { multiple = true; }
                    else { result = Some(decode_ms(&row, kind)); }
                }
            }
            if multiple { return Err(AggregateError::ScalarShape); }
            result.ok_or(AggregateError::ScalarShape)?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(crate::Entity, Debug)]
    #[table(name = "CountProbe", sqlite)]
    struct Probe {
        #[key(name = "Id")]
        id: i32,
        #[column(name = "Bucket")]
        bucket: i32,
        #[column(name = "Flag")]
        flag: bool,
    }

    #[test]
    fn scalar_plan_dialects_filters_and_top() {
        for (dialect, predicate, count, limited, exists) in [
            (SqlDialect::Sqlite, " WHERE (CountProbe.Bucket = ?1) AND (CountProbe.Flag = ?2)",
             "SELECT COUNT(*) AS rq_scalar", "SELECT COUNT(*) AS rq_scalar FROM (SELECT 1 AS rq_one",
             "SELECT EXISTS(SELECT 1"),
            (SqlDialect::Postgres, " WHERE (CountProbe.Bucket = $1) AND (CountProbe.Flag = $2)",
             "SELECT COUNT(*) AS rq_scalar", "SELECT COUNT(*) AS rq_scalar FROM (SELECT 1 AS rq_one",
             "SELECT EXISTS(SELECT 1"),
            (SqlDialect::Mssql, " WHERE (CountProbe.Bucket = @P1) AND (CountProbe.Flag = @P2)",
             "SELECT COUNT_BIG(*) AS rq_scalar", "SELECT COUNT_BIG(*) AS rq_scalar FROM (SELECT TOP(2) 1 AS rq_one",
             "SELECT CAST(CASE WHEN EXISTS(SELECT 1"),
        ] {
            let q = || Query::<Probe>::with_dialect("CountProbe", dialect)
                .Where(crate::condition!(Probe::bucket == 1))
                .Where(crate::condition!(Probe::flag == true));
            let from = format!(" FROM CountProbe{predicate}");
            let params = vec![SqlParam::I32(1), SqlParam::Bool(true)];
            assert_eq!(q().aggregate_plan(Kind::Count).unwrap(), Some((format!("{count}{from}"), params.clone())));
            let limit_tail = if dialect == SqlDialect::Mssql { ") AS rq_limited" } else { " LIMIT 2) AS rq_limited" };
            let ordered = q().OrderByDesc(Probe::columns().id).unwrap().Top(2);
            assert_eq!(ordered.aggregate_plan(Kind::Count).unwrap(), Some((format!("{limited}{from}{limit_tail}"), params.clone())));
            let exists_tail = if dialect == SqlDialect::Mssql { ") THEN 1 ELSE 0 END AS bit) AS rq_scalar" } else { ") AS rq_scalar" };
            assert_eq!(q().aggregate_plan(Kind::Any).unwrap(), Some((format!("{exists}{from}{exists_tail}"), params.clone())));
            assert_eq!(q().Top(2).aggregate_plan(Kind::Any).unwrap(), Some((format!("{exists}{from}{exists_tail}"), params)));
            assert_eq!(q().Top(0).aggregate_plan(Kind::Count).unwrap(), None);
            assert_eq!(q().Top(0).aggregate_plan(Kind::Any).unwrap(), None);
        }
    }

    #[derive(crate::Entity, Debug)]
    #[table(name = "Count Probe")]
    struct NonCanonicalIdentifier {
        #[key(name = "Id")]
        id: i32,
    }

    #[test]
    fn scalar_plan_invalid_precedence() {
        let q = || Query::<Probe>::with_dialect("Wrong", SqlDialect::Sqlite);
        assert_eq!(q().Top(-1).aggregate_plan(Kind::Count), Err(AggregateError::NegativeLimit));
        assert_eq!(q().OrderBy("CountProbe.Id").Top(0).aggregate_plan(Kind::Any), Err(AggregateError::TableMismatch));
        let q = Query::<NonCanonicalIdentifier>::with_dialect("Count Probe", SqlDialect::Postgres).Top(0);
        assert_eq!(q.aggregate_plan(Kind::Count), Err(AggregateError::UnsupportedIdentifier));
    }

    #[test]
    fn scalar_shape_and_sqlite_types() {
        use OwnedSqliteValue as V;
        let row = |columns: Vec<&str>, values| OwnedSqliteRow {
            columns: Arc::new(columns.into_iter().map(str::to_owned).collect()), values,
        };
        let decode = |value, kind| decode_sqlite(&row(vec!["rq_scalar"], vec![value]), kind);
        assert_eq!(decode(V::Integer(8), Kind::Count), Ok(Scalar::Count(8)));
        assert_eq!(decode(V::Integer(0), Kind::Any), Ok(Scalar::Any(false)));
        assert_eq!(decode(V::Integer(1), Kind::Any), Ok(Scalar::Any(true)));
        assert_eq!(decode(V::Integer(-1), Kind::Count), Err(AggregateError::NegativeCount));
        assert_eq!(decode(V::Integer(2), Kind::Any), Err(AggregateError::TypeMismatch));
        assert_eq!(decode(V::Real(1.0), Kind::Count), Err(AggregateError::TypeMismatch));
        assert_eq!(decode(V::Text(b"1".to_vec()), Kind::Any), Err(AggregateError::TypeMismatch));
        assert_eq!(decode(V::Null, Kind::Count), Err(AggregateError::UnexpectedNull));
        assert_eq!(decode(V::Null, Kind::Any), Err(AggregateError::UnexpectedNull));
        assert_eq!(decode_sqlite(&row(vec!["other"], vec![V::Integer(0)]), Kind::Count), Err(AggregateError::ScalarShape));
        assert_eq!(decode_sqlite(&row(vec!["rq_scalar","other"], vec![V::Integer(0),V::Integer(1)]), Kind::Any), Err(AggregateError::ScalarShape));
        assert_eq!(decode_sqlite(&row(vec!["rq_scalar"], vec![]), Kind::Count), Err(AggregateError::ScalarShape));
        assert_eq!(only_row::<i32>(&[]), Err(AggregateError::ScalarShape));
        assert_eq!(only_row(&[1,2]), Err(AggregateError::ScalarShape));
    }

    #[tokio::test]
    #[ignore]
    async fn native_scalar_pg_types() -> anyhow::Result<()> {
        anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
        let db = crate::connect_postgres("localhost", 5432, "tempdb", "postgres", "YourStrong!Passw0rd").await?;
        let DatabaseRef::Postgres(client) = &db else { anyhow::bail!("expected PostgreSQL"); };
        for (sql, kind, expected) in [
            ("SELECT 2::BIGINT AS rq_scalar", Kind::Count, Ok(Scalar::Count(2))),
            ("SELECT true AS rq_scalar", Kind::Any, Ok(Scalar::Any(true))),
            ("SELECT false AS rq_scalar", Kind::Any, Ok(Scalar::Any(false))),
            ("SELECT NULL::BIGINT AS rq_scalar", Kind::Count, Err(AggregateError::UnexpectedNull)),
            ("SELECT NULL::BOOL AS rq_scalar", Kind::Any, Err(AggregateError::UnexpectedNull)),
            ("SELECT -1::BIGINT AS rq_scalar", Kind::Count, Err(AggregateError::NegativeCount)),
            ("SELECT 1::INTEGER AS rq_scalar", Kind::Count, Err(AggregateError::TypeMismatch)),
            ("SELECT 1::BIGINT AS rq_scalar", Kind::Any, Err(AggregateError::TypeMismatch)),
            ("SELECT 1::BIGINT AS rq_scalar, 2 AS extra", Kind::Count, Err(AggregateError::ScalarShape)),
            ("SELECT 1::BIGINT AS other", Kind::Count, Err(AggregateError::ScalarShape)),
        ] {
            let rows = client.query(sql, &[]).await?;
            assert_eq!(decode_pg(only_row(&rows)?, kind), expected);
        }
        let rows = client.query("SELECT 1::BIGINT AS rq_scalar WHERE false", &[]).await?;
        assert!(matches!(only_row(&rows), Err(AggregateError::ScalarShape)));
        let rows = client.query("SELECT 1::BIGINT AS rq_scalar UNION ALL SELECT 2::BIGINT", &[]).await?;
        assert!(matches!(only_row(&rows), Err(AggregateError::ScalarShape)));
        assert_eq!(execute_scalar(&db, "SELECT 1::BIGINT AS rq_scalar WHERE false".to_owned(), vec![], Kind::Count).await, Err(AggregateError::ScalarShape));
        assert_eq!(execute_scalar(&db, "SELECT 1::BIGINT AS rq_scalar UNION ALL SELECT 2::BIGINT".to_owned(), vec![], Kind::Count).await, Err(AggregateError::ScalarShape));
        Ok(())
    }

    #[tokio::test]
    #[ignore]
    async fn native_scalar_ms_types() -> anyhow::Result<()> {
        anyhow::ensure!(std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"), "requires isolated GitHub Actions service");
        let db = crate::connect_mssql("localhost", 1433, "tempdb", "sa", "YourStrong!Passw0rd").await?;
        let DatabaseRef::Mssql(client) = &db else { anyhow::bail!("expected SQL Server"); };
        let mut guard = client.lock().await;
        for (sql, kind, expected) in [
            ("SELECT CAST(2 AS BIGINT) AS rq_scalar", Kind::Count, Ok(Scalar::Count(2))),
            ("SELECT CAST(1 AS bit) AS rq_scalar", Kind::Any, Ok(Scalar::Any(true))),
            ("SELECT CAST(0 AS bit) AS rq_scalar", Kind::Any, Ok(Scalar::Any(false))),
            ("SELECT CAST(NULL AS BIGINT) AS rq_scalar", Kind::Count, Err(AggregateError::UnexpectedNull)),
            ("SELECT CAST(NULL AS bit) AS rq_scalar", Kind::Any, Err(AggregateError::UnexpectedNull)),
            ("SELECT CAST(NULL AS INT) AS rq_scalar", Kind::Count, Err(AggregateError::TypeMismatch)),
            ("SELECT CAST(NULL AS BIGINT) AS rq_scalar", Kind::Any, Err(AggregateError::TypeMismatch)),
            ("SELECT CAST(-1 AS BIGINT) AS rq_scalar", Kind::Count, Err(AggregateError::NegativeCount)),
            ("SELECT CAST(1 AS INT) AS rq_scalar", Kind::Count, Err(AggregateError::TypeMismatch)),
            ("SELECT CAST(1 AS BIGINT) AS rq_scalar", Kind::Any, Err(AggregateError::TypeMismatch)),
            ("SELECT CAST(1 AS BIGINT) AS rq_scalar, 2 AS extra", Kind::Count, Err(AggregateError::ScalarShape)),
            ("SELECT CAST(1 AS BIGINT) AS other", Kind::Count, Err(AggregateError::ScalarShape)),
        ] {
            let results = guard.simple_query(sql).await?.into_results().await?;
            assert_eq!(decode_ms(only_row(only_row(&results)?)?, kind), expected);
        }
        let results = guard.simple_query("SELECT CAST(1 AS BIGINT) AS rq_scalar WHERE 1=0").await?.into_results().await?;
        assert!(matches!(only_row(&results).and_then(|rows| only_row(rows)), Err(AggregateError::ScalarShape)));
        let results = guard.simple_query("SELECT CAST(1 AS BIGINT) AS rq_scalar UNION ALL SELECT CAST(2 AS BIGINT)").await?.into_results().await?;
        assert!(matches!(only_row(&results).and_then(|rows| only_row(rows)), Err(AggregateError::ScalarShape)));
        drop(guard);
        assert_eq!(execute_scalar(&db, "SELECT CAST(1 AS BIGINT) AS rq_scalar WHERE 1=0".to_owned(), vec![], Kind::Count).await, Err(AggregateError::ScalarShape));
        assert_eq!(execute_scalar(&db, "SELECT CAST(1 AS BIGINT) AS rq_scalar UNION ALL SELECT CAST(2 AS BIGINT)".to_owned(), vec![], Kind::Count).await, Err(AggregateError::ScalarShape));
        Ok(())
    }
}
