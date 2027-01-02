//! Checked base-entity DTO projections. Derived metadata is validated anew
//! before rendering; existing full-entity query APIs remain unchanged.
use super::*;
use crate::mapping::FromRowNamed;
use crate::sqlite_mapping::{OwnedSqliteRow, SqliteMappingError, SqliteRow};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ProjectionError {
    #[error("projection requires the canonical base table")] TableMismatch,
    #[error("projection identifier is not supported")] UnsupportedIdentifier,
    #[error("projection does not support joins")] UnsupportedJoin,
    #[error("projection does not support raw order")] RawOrderUnsupported,
    #[error("projection limit must be non-negative")] NegativeLimit,
    #[error("projection cannot be empty")] EmptyProjection,
    #[error("projection column is unknown")] UnknownColumn,
    #[error("projection column is ambiguous")] AmbiguousColumn,
    #[error("projection column is ignored")] IgnoredColumn,
    #[error("projection column is duplicated")] DuplicateColumn,
    #[error("projection database reference not set")] MissingDatabase,
    #[error("projection dialect and database backend do not match")] BackendMismatch,
    #[error("projection base entity does not enable SQLite mapping")] MappingNotEnabled,
    #[error("projection result alias is missing")] MissingAlias,
    #[error("projection result alias is duplicated")] DuplicateAlias,
    #[error("required projection value is NULL")] UnexpectedNull,
    #[error("projection value has an incompatible type")] TypeMismatch,
    #[error("projection value could not be read")] NativeRead,
}

/// A derived, owned DTO for one exact base entity.
pub trait Projection: Sized {
    type Entity: Entity + FromRowNamed + OrderColumns;
    #[doc(hidden)]
    fn __columns() -> Vec<OrderColumn<Self::Entity>>;
    #[doc(hidden)]
    fn __decode(row: &ProjectionRow<'_>) -> std::result::Result<Self, ProjectionError>;
}

enum ProjectionRowKind<'a> {
    Sqlite(&'a OwnedSqliteRow),
    Postgres(&'a tokio_postgres::Row),
    Mssql(&'a tiberius::Row),
}

/// Derive-only row adapter. No public constructor or raw SQL entry point.
#[doc(hidden)]
pub struct ProjectionRow<'a>(ProjectionRowKind<'a>);

fn alias_index<'a>(names: impl Iterator<Item=&'a str>, alias: &str) -> std::result::Result<usize,ProjectionError> {
    let mut found=None;
    let mut exact=false;
    for (index,name) in names.enumerate() {
        if name.eq_ignore_ascii_case(alias) {
            if found.is_some() { return Err(ProjectionError::DuplicateAlias); }
            found=Some(index);
            exact=name==alias;
        }
    }
    match found {
        Some(index) if exact => Ok(index),
        _ => Err(ProjectionError::MissingAlias),
    }
}
fn sqlite_error(error: SqliteMappingError) -> ProjectionError {
    match error {
        SqliteMappingError::MissingColumn { .. } => ProjectionError::MissingAlias,
        SqliteMappingError::UnexpectedNull { .. } => ProjectionError::UnexpectedNull,
        SqliteMappingError::TypeMismatch { .. } | SqliteMappingError::InvalidValue { .. } => ProjectionError::TypeMismatch,
        _ => ProjectionError::NativeRead,
    }
}
mod scalar_sealed {
    pub trait Sealed {}
}
/// Only the eight owned primitive and optional forms implement this trait.
#[doc(hidden)]
pub trait ProjectionScalar: scalar_sealed::Sealed + Sized {
    fn __decode(row: &ProjectionRow<'_>, alias: &str) -> std::result::Result<Self,ProjectionError>;
}
macro_rules! projection_scalar {
    ($ty:ty, $ms:ty, $convert:expr) => {
        impl scalar_sealed::Sealed for $ty {}
        impl scalar_sealed::Sealed for Option<$ty> {}
        impl ProjectionScalar for $ty {
            fn __decode(row:&ProjectionRow<'_>,alias:&str)->std::result::Result<Self,ProjectionError> {
                <Option<$ty> as ProjectionScalar>::__decode(row,alias)?.ok_or(ProjectionError::UnexpectedNull)
            }
        }
        impl ProjectionScalar for Option<$ty> {
            fn __decode(row:&ProjectionRow<'_>,alias:&str)->std::result::Result<Self,ProjectionError> {
                match &row.0 {
                    ProjectionRowKind::Sqlite(row) => {
                        alias_index(row.columns.iter().map(String::as_str),alias)?;
                        SqliteRow::from_owned(row).get::<Option<$ty>>(alias).map_err(sqlite_error)
                    }
                    ProjectionRowKind::Postgres(row) => {
                        let index=alias_index(row.columns().iter().map(|c| c.name()),alias)?;
                        if !<$ty as tokio_postgres::types::FromSql>::accepts(row.columns()[index].type_()) {
                            return Err(ProjectionError::TypeMismatch);
                        }
                        row.try_get::<usize,Option<$ty>>(index).map_err(|_|ProjectionError::NativeRead)
                    }
                    ProjectionRowKind::Mssql(row) => {
                        let index=alias_index(row.columns().iter().map(|c| c.name()),alias)?;
                        row.try_get::<$ms,_>(index).map(|value|value.map($convert)).map_err(|e| match e {
                            tiberius::error::Error::Conversion(_) => ProjectionError::TypeMismatch,
                            _ => ProjectionError::NativeRead,
                        })
                    }
                }
            }
        }
    };
}
projection_scalar!(i32,i32,|v|v);
projection_scalar!(i64,i64,|v|v);
projection_scalar!(bool,bool,|v|v);
projection_scalar!(String,&str,|v:&str|v.to_owned());

/// Consuming transition: filtering, typed order and Top are configured on Query.
pub struct ProjectedQuery<P: Projection> {
    query: Query<P::Entity>,
    columns: Vec<&'static str>,
}
impl<T> Query<T>
where T: Entity + FromRowNamed,
{
    #[allow(non_snake_case)]
    pub fn Select<P: Projection<Entity=T>>(self) -> std::result::Result<ProjectedQuery<P>,ProjectionError>
    where T: OrderColumns {
        let table=T::table();
        if self.table!=table.name { return Err(ProjectionError::TableMismatch); }
        if !supported_order_identifier(table.name) { return Err(ProjectionError::UnsupportedIdentifier); }
        if !self.joins.is_empty() { return Err(ProjectionError::UnsupportedJoin); }
        if self.order_by.is_some() { return Err(ProjectionError::RawOrderUnsupported); }
        if self.top.is_some_and(|n|n<0) { return Err(ProjectionError::NegativeLimit); }
        let descriptors=P::__columns();
        if descriptors.is_empty() { return Err(ProjectionError::EmptyProjection); }
        let mut columns:Vec<&'static str>=Vec::new();
        for descriptor in descriptors {
            let name=descriptor.column;
            if !supported_order_identifier(name) { return Err(ProjectionError::UnsupportedIdentifier); }
            let Some(column)=table.columns.iter().find(|c|c.name==name) else { return Err(ProjectionError::UnknownColumn); };
            if table.columns.iter().filter(|c|c.name.eq_ignore_ascii_case(name)).count()!=1 { return Err(ProjectionError::AmbiguousColumn); }
            if column.ignore { return Err(ProjectionError::IgnoredColumn); }
            if columns.iter().any(|c|c.eq_ignore_ascii_case(name)) { return Err(ProjectionError::DuplicateColumn); }
            columns.push(name);
        }
        Ok(ProjectedQuery{query:self,columns})
    }
}
impl<P: Projection> ProjectedQuery<P> {
    pub fn try_to_sql(&self) -> std::result::Result<(String,Vec<SqlParam>),ProjectionError> {
        let selection=self.columns.iter().enumerate().map(|(i,column)|format!("{}.{} AS rq_proj_{i}",self.query.table,column)).collect::<Vec<_>>().join(", ");
        Ok(self.query.render_sql_selection(&selection))
    }
    pub async fn to_list_async(self) -> std::result::Result<Vec<P>,ProjectionError> {
        let (sql,params)=self.try_to_sql()?;
        let db=self.query.db.as_ref().ok_or(ProjectionError::MissingDatabase)?;
        match (self.query.dialect,db.as_ref()) {
            (SqlDialect::Sqlite,DatabaseRef::Sqlite(_)) => {
                if !P::Entity::supports_sqlite() { return Err(ProjectionError::MappingNotEnabled); }
            }
            (SqlDialect::Postgres,DatabaseRef::Postgres(_)) | (SqlDialect::Mssql,DatabaseRef::Mssql(_)) => {}
            _ => return Err(ProjectionError::BackendMismatch),
        }
        if self.query.top==Some(0) { return Ok(Vec::new()); }
        Query::<P::Entity>::execute_rows(db.as_ref(),sql,params,
            |row|P::__decode(&ProjectionRow(ProjectionRowKind::Sqlite(row))).map_err(Into::into),
            |row|P::__decode(&ProjectionRow(ProjectionRowKind::Mssql(row))).map_err(Into::into),
            |row|P::__decode(&ProjectionRow(ProjectionRowKind::Postgres(row))).map_err(Into::into),
        ).await.map_err(|e|e.downcast::<ProjectionError>().unwrap_or(ProjectionError::NativeRead))
    }
    pub async fn to_single_async(mut self) -> std::result::Result<Option<P>,ProjectionError> {
        self.query.top=Some(self.query.top.unwrap_or(1).min(1));
        Ok(self.to_list_async().await?.pop())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_mapping::OwnedSqliteValue;

    #[test]
    fn b08_projection_alias_identity_and_native_storage() {
        let make=|columns:Vec<&str>, values| OwnedSqliteRow {
            columns: std::sync::Arc::new(columns.into_iter().map(str::to_owned).collect()), values
        };
        let missing=make(vec!["other"],vec![OwnedSqliteValue::Null]);
        let duplicate=make(vec!["rq_proj_0","RQ_PROJ_0"],vec![OwnedSqliteValue::Null,OwnedSqliteValue::Null]);
        let null=make(vec!["rq_proj_0"],vec![OwnedSqliteValue::Null]);
        let bad=make(vec!["rq_proj_0"],vec![OwnedSqliteValue::Integer(12)]);
        let decode=|row:&OwnedSqliteRow| <Option<String> as ProjectionScalar>::__decode(&ProjectionRow(ProjectionRowKind::Sqlite(row)),"rq_proj_0");
        assert_eq!(decode(&missing),Err(ProjectionError::MissingAlias));
        assert_eq!(decode(&duplicate),Err(ProjectionError::DuplicateAlias));
        assert_eq!(decode(&null),Ok(None));
        assert_eq!(decode(&bad),Err(ProjectionError::TypeMismatch));
        assert_eq!(<String as ProjectionScalar>::__decode(&ProjectionRow(ProjectionRowKind::Sqlite(&null)),"rq_proj_0"),Err(ProjectionError::UnexpectedNull));
    }
}
