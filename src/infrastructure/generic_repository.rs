use std::marker::PhantomData;
use std::sync::Arc;

use async_trait::async_trait;

use crate::db::{DatabaseRef, DbKind};
use crate::mapping::{Entity, FromRowNamed, KeyMeta, Persistable, TableMeta, Validatable};
use crate::query::{DualQuery, Expr, PlaceholderStyle, Query, SqlDialect, SqlParam};
use crate::repository::{Crud, QueryExecutor, Repository};
use anyhow::{anyhow, Result};

/// Rejection by entity validation in ordinary repository INSERT or UPDATE.
/// Original validator messages are deliberately not retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityValidationError {
    Rejected,
}

impl std::fmt::Display for EntityValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Entity validation failed")
    }
}

impl std::error::Error for EntityValidationError {}


// Synchronous metadata validation is shared by the actual lookup terminal.
// Keep it outside async_trait's generated future for direct line coverage.
fn lookup_key(table: &TableMeta, kind: DbKind) -> Result<&KeyMeta> {
    if matches!(kind, DbKind::Sqlite) {
        let [key] = table.keys else {
            return Err(anyhow!("SQLite key lookup requires exactly one primary key"));
        };
        Ok(key)
    } else {
        // Preserve server first-key selection and the historical keyless error.
        table.keys.first().ok_or_else(|| anyhow!("no primary key metadata"))
    }
}

// Build only SQLite UPDATE statements; the server builders remain unchanged.
fn sqlite_update_statement<T: Entity + FromRowNamed + Persistable>(entity: &T) -> Result<(String, Vec<SqlParam>)> {
    use crate::SqliteUpdateError;
    if !T::supports_sqlite() {
        return Err(SqliteUpdateError::MappingNotEnabled.into());
    }
    let table = T::table();
    if table.keys.is_empty() || table.keys.iter().any(|key| key.is_identity || key.ignore_in_update) {
        return Err(SqliteUpdateError::ExplicitKeyRequired.into());
    }
    let mut key_names = std::collections::HashSet::with_capacity(table.keys.len());
    for key in table.keys {
        if !key_names.insert(key.column.to_ascii_lowercase()) {
            return Err(SqliteUpdateError::DuplicateColumn.into());
        }
    }
    let values = entity.sqlite_update_values().ok_or(SqliteUpdateError::MappingNotEnabled)?;
    let mut names = std::collections::HashSet::with_capacity(values.len());
    let mut key_values = std::collections::HashMap::with_capacity(table.keys.len());
    let mut sets = Vec::new();
    let mut params = Vec::new();
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    for (name, value) in values {
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(SqliteUpdateError::DuplicateColumn.into());
        }
        if key_names.contains(&name.to_ascii_lowercase()) {
            if !matches!(value, SqlParam::Null) {
                key_values.insert(name.to_ascii_lowercase(), value);
            }
        } else {
            sets.push(format!("{} = ?{}", quote(name), params.len() + 1));
            params.push(value);
        }
    }
    let mut predicates = Vec::with_capacity(table.keys.len());
    for key in table.keys {
        let value = key_values.remove(&key.column.to_ascii_lowercase())
            .ok_or(SqliteUpdateError::MissingKeyValue)?;
        params.push(value);
        predicates.push(format!("{} = ?{}", quote(key.column), params.len()));
    }
    if sets.is_empty() {
        return Err(SqliteUpdateError::NoUpdateColumns.into());
    }
    let sql = format!("UPDATE OR ABORT {} SET {} WHERE {}",
        quote(table.name), sets.join(", "), predicates.join(" AND "));
    Ok((sql, params))
}

// Shared SQLite DELETE metadata validation; never reduce composite metadata.
fn sqlite_delete_key<T: Entity + FromRowNamed>() -> Result<&'static KeyMeta> {
    use crate::SqliteDeleteError;
    if !T::supports_sqlite() {
        return Err(SqliteDeleteError::MappingNotEnabled.into());
    }
    let table = T::table();
    let [key] = table.keys else {
        return Err(SqliteDeleteError::ExplicitKeyRequired.into());
    };
    if key.is_identity {
        return Err(SqliteDeleteError::ExplicitKeyRequired.into());
    }
    Ok(key)
}

// SQLite-only rendering; values always travel through the existing binding.
fn sqlite_delete_statement<T: Entity + FromRowNamed>(value: SqlParam) -> Result<(String, Vec<SqlParam>)> {
    use crate::SqliteDeleteError;
    let key = sqlite_delete_key::<T>()?;
    let table = T::table();
    if matches!(value, SqlParam::Null) {
        return Err(SqliteDeleteError::MissingKeyValue.into());
    }
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let sql = format!("DELETE FROM {} WHERE {} = ?1", quote(table.name), quote(key.column));
    Ok((sql, vec![value]))
}

// Extract only the supported single key, never use an entity's non-key fields.
fn sqlite_entity_delete_key<T: Entity + FromRowNamed>(entity: &T) -> Result<SqlParam> {
    use crate::{DictionaryKey, SqliteDeleteError};
    let key = sqlite_delete_key::<T>()?;
    // The legacy derive excludes this key from its entity DELETE predicate.
    // Reject rather than silently broadening the operation.
    if key.ignore_in_update {
        return Err(SqliteDeleteError::ExplicitKeyRequired.into());
    }
    use crate::DictionaryKeyKind;
    match (T::sqlite_dictionary_key_kind(), entity.sqlite_dictionary_key()) {
        (Some(DictionaryKeyKind::Int), Some(DictionaryKey::Int(value))) => Ok(SqlParam::I32(value)),
        (Some(DictionaryKeyKind::String), Some(DictionaryKey::String(value))) => Ok(SqlParam::Text(value)),
        (Some(DictionaryKeyKind::Guid), Some(DictionaryKey::Guid(value))) => Ok(SqlParam::Uuid(value)),
        _ => Err(SqliteDeleteError::MissingKeyValue.into()),
    }
}

// Composite entity DELETE consumes only named key values, never a partial key.
fn sqlite_composite_entity_delete_statement<T: Entity + FromRowNamed + Persistable>(entity: &T) -> Result<(String, Vec<SqlParam>)> {
    use crate::SqliteDeleteError;
    if !T::supports_sqlite() {
        return Err(SqliteDeleteError::MappingNotEnabled.into());
    }
    let table = T::table();
    if table.keys.len() < 2 || table.keys.iter().any(|key| key.is_identity || key.ignore_in_update) {
        return Err(SqliteDeleteError::ExplicitKeyRequired.into());
    }
    let mut names = std::collections::HashSet::with_capacity(table.keys.len());
    for key in table.keys {
        if !names.insert(key.column.to_ascii_lowercase()) {
            return Err(SqliteDeleteError::ExplicitKeyRequired.into());
        }
    }
    let values = entity.sqlite_update_values().ok_or(SqliteDeleteError::MappingNotEnabled)?;
    let mut keys = std::collections::HashMap::with_capacity(table.keys.len());
    for (name, value) in values {
        let name = name.to_ascii_lowercase();
        if names.contains(&name) && (matches!(value, SqlParam::Null) || keys.insert(name, value).is_some()) {
            return Err(SqliteDeleteError::MissingKeyValue.into());
        }
    }
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let mut params = Vec::with_capacity(table.keys.len());
    let mut predicates = Vec::with_capacity(table.keys.len());
    for key in table.keys {
        params.push(keys.remove(&key.column.to_ascii_lowercase()).ok_or(SqliteDeleteError::MissingKeyValue)?);
        predicates.push(format!("{} = ?{}", quote(key.column), params.len()));
    }
    Ok((format!("DELETE FROM {} WHERE {}", quote(table.name), predicates.join(" AND ")), params))
}

// Validate every explicit key part before constructing the bound INSERT.
pub(crate) fn sqlite_explicit_insert_statement<T: Entity + FromRowNamed + Persistable>(entity: &T) -> Result<(String, Vec<SqlParam>)> {
    use crate::SqliteInsertError;
    if !T::supports_sqlite() {
        return Err(SqliteInsertError::MappingNotEnabled.into());
    }
    let table = T::table();
    if table.keys.is_empty() || table.keys.iter().any(|key| key.is_identity || key.ignore_in_insert) {
        return Err(SqliteInsertError::ExplicitKeyRequired.into());
    }
    let values = entity.sqlite_insert_values().ok_or(SqliteInsertError::MappingNotEnabled)?;
    let mut names = std::collections::HashSet::with_capacity(values.len());
    for (name, _) in &values {
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(SqliteInsertError::DuplicateColumn.into());
        }
    }
    let mut key_names = std::collections::HashSet::with_capacity(table.keys.len());
    for key in table.keys {
        if !key_names.insert(key.column.to_ascii_lowercase()) {
            return Err(SqliteInsertError::DuplicateColumn.into());
        }
        if !values.iter().any(|(column, value)| column.eq_ignore_ascii_case(key.column) && !matches!(value, SqlParam::Null)) {
            return Err(SqliteInsertError::MissingKeyValue.into());
        }
    }
    // SQLite identifiers are not parameters. Quote each metadata name
    // separately; values always travel through numbered placeholders.
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let columns = values.iter().map(|(name, _)| quote(name)).collect::<Vec<_>>();
    let placeholders = (1..=values.len()).map(|index| format!("?{index}")).collect::<Vec<_>>();
    // Override table-level REPLACE/IGNORE conflict policies: this
    // terminal does not replace rows on constraint conflicts. Physical
    // uniqueness and trigger effects are the schema's responsibility.
    let sql = format!("INSERT OR ABORT INTO {} ({}) VALUES ({})",
        quote(table.name), columns.join(", "), placeholders.join(", "));
    let params = values.into_iter().map(|(_, value)| value).collect();
    Ok((sql, params))
}

// The generated-key terminal never consumes a supplied key value.
fn sqlite_generated_insert_statement<T: Entity + FromRowNamed + Persistable>(entity: &T) -> Result<(String, Vec<SqlParam>, &'static str, &'static str, Vec<&'static str>)> {
    use crate::SqliteInsertError;
    if !T::supports_sqlite() {
        return Err(SqliteInsertError::MappingNotEnabled.into());
    }
    let table = T::table();
    let [key] = table.keys else {
        return Err(SqliteInsertError::GeneratedKeyRequired.into());
    };
    if !key.is_identity {
        return Err(SqliteInsertError::GeneratedKeyRequired.into());
    }
    let values = entity.sqlite_insert_values().ok_or(SqliteInsertError::MappingNotEnabled)?;
    let mut names = std::collections::HashSet::with_capacity(values.len());
    for (name, _) in &values {
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(SqliteInsertError::DuplicateColumn.into());
        }
        if name.eq_ignore_ascii_case(key.column) {
            return Err(SqliteInsertError::GeneratedKeyRequired.into());
        }
    }
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let sql = if values.is_empty() {
        format!("INSERT OR ABORT INTO {} DEFAULT VALUES RETURNING {}", quote(table.name), quote(key.column))
    } else {
        let columns = values.iter().map(|(name, _)| quote(name)).collect::<Vec<_>>();
        let placeholders = (1..=values.len()).map(|index| format!("?{index}")).collect::<Vec<_>>();
        format!("INSERT OR ABORT INTO {} ({}) VALUES ({}) RETURNING {}",
            quote(table.name), columns.join(", "), placeholders.join(", "), quote(key.column))
    };
    let aliases = values.iter().filter_map(|(name, _)| {
        ["rowid", "_rowid_", "oid"].iter().any(|alias| name.eq_ignore_ascii_case(alias)).then_some(*name)
    }).collect();
    Ok((sql, values.into_iter().map(|(_, value)| value).collect(), table.name, key.column, aliases))
}

pub struct GenericRepository<T> {
    db: Arc<DatabaseRef>,
    _t: PhantomData<T>,
}

impl<T> GenericRepository<T> {
    pub fn new(db: DatabaseRef) -> Self {
        Self {
            db: Arc::new(db),
            _t: PhantomData,
        }
    }
}

impl<T> GenericRepository<T>
where
    T: Entity + FromRowNamed + Validatable + Persistable + Send + Sync,
{
    /// Insert a SQLite entity with one database-generated integer key and
    /// return the generated identifier. Other backends are not supported.
    pub async fn insert_returning_id_async(&self, entity: &T) -> Result<i64> {
        let DatabaseRef::Sqlite(conn) = self.db.as_ref() else {
            return Err(crate::SqliteInsertError::BackendUnsupported.into());
        };
        entity.validate().map_err(|_| crate::SqliteInsertError::Validation)?;
        let (sql, params, table, key, aliases) = sqlite_generated_insert_statement(entity)?;
        conn.insert_returning_id(sql, params, table, key, aliases).await
    }
}

impl<T> Clone for GenericRepository<T> {
    fn clone(&self) -> Self {
        Self {
            db: self.db.clone(),
            _t: PhantomData,
        }
    }
}

#[async_trait]
impl<T> QueryExecutor<T> for GenericRepository<T>
where
    T: Entity + FromRowNamed + Validatable + Persistable + Send + Sync,
{
    fn Select(&self) -> Query<T> {
        let dialect = match self.db.as_ref().kind() {
            DbKind::Mssql => SqlDialect::Mssql,
            DbKind::Postgres => SqlDialect::Postgres,
            DbKind::Sqlite => SqlDialect::Sqlite,
        };
        Query::with_dialect(T::table().name, dialect).with_db(self.db.clone())
    }

    async fn get_by_key_async(&self, key: SqlParam) -> Result<Option<T>> {
        let table = T::table();
        let pk = lookup_key(table, self.db.as_ref().kind())?;
        let expr = Expr::Col(format!("{}.{}", table.name, pk.column)).eq(Expr::Param(key));
        self.Select().Where(expr).to_single_async().await
    }
}

impl<T, U> GenericRepository<(T, U)>
where
    T: Entity + crate::mapping::FromRowWithPrefix + Send + Sync,
    U: Entity + crate::mapping::FromRowWithPrefix + Send + Sync,
{
    pub fn Select(&self) -> DualQuery<T, U> {
        let dialect = match self.db.as_ref().kind() {
            DbKind::Mssql => SqlDialect::Mssql,
            DbKind::Postgres => SqlDialect::Postgres,
            DbKind::Sqlite => SqlDialect::Sqlite,
        };
        DualQuery::<T, U>::with_dialect(dialect).with_db(self.db.clone())
    }
}

#[async_trait]
impl<T> Crud<T> for GenericRepository<T>
where
    T: Entity + FromRowNamed + Validatable + Persistable + Send + Sync,
{
    async fn insert_async(&self, entity: &T) -> Result<()> {
        entity.validate().map_err(|_| EntityValidationError::Rejected)?;
        if let DatabaseRef::Sqlite(conn) = self.db.as_ref() {
            let (sql, params) = sqlite_explicit_insert_statement(entity)?;
            return conn.insert_row(sql, params).await;
        }
        let style = match self.db.as_ref().kind() {
            DbKind::Mssql => PlaceholderStyle::AtP,
            DbKind::Postgres => PlaceholderStyle::Dollar,
            DbKind::Sqlite => return Err(anyhow!("SQLite CRUD is not implemented yet")),
        };
        let (sql, params, _has_identity) = entity.build_insert(style);
        execute(&self.db, &sql, &params).await.map(|_| ())
    }

    async fn update_async(&self, entity: &T) -> Result<()> {
        entity.validate().map_err(|_| EntityValidationError::Rejected)?;
        if let DatabaseRef::Sqlite(conn) = self.db.as_ref() {
            let (sql, params) = sqlite_update_statement(entity)?;
            return conn.update_row(sql, params).await;
        }
        let style = match self.db.as_ref().kind() {
            DbKind::Mssql => PlaceholderStyle::AtP,
            DbKind::Postgres => PlaceholderStyle::Dollar,
            DbKind::Sqlite => return Err(anyhow!("SQLite CRUD is not implemented yet")),
        };
        let (sql, params) = entity.build_update(style);
        execute(&self.db, &sql, &params).await.map(|_| ())
    }

    async fn delete_by_entity_async(&self, entity: &T) -> Result<()> {
        if let DatabaseRef::Sqlite(conn) = self.db.as_ref() {
            if T::table().keys.len() > 1 {
                let (sql, params) = sqlite_composite_entity_delete_statement(entity)?;
                return conn.delete_row(sql, params).await;
            }
            let key = sqlite_entity_delete_key(entity)?;
            return self.delete_by_key_async(key).await;
        }
        let style = match self.db.as_ref().kind() {
            DbKind::Mssql => PlaceholderStyle::AtP,
            DbKind::Postgres => PlaceholderStyle::Dollar,
            DbKind::Sqlite => return Err(anyhow!("SQLite CRUD is not implemented yet")),
        };
        let (sql, params) = entity.build_delete(style);
        execute(&self.db, &sql, &params).await.map(|_| ())
    }

    async fn delete_by_key_async(&self, key: SqlParam) -> Result<()> {
        if let DatabaseRef::Sqlite(conn) = self.db.as_ref() {
            let (sql, params) = sqlite_delete_statement::<T>(key)?;
            return conn.delete_row(sql, params).await;
        }
        let style = match self.db.as_ref().kind() {
            DbKind::Mssql => PlaceholderStyle::AtP,
            DbKind::Postgres => PlaceholderStyle::Dollar,
            DbKind::Sqlite => return Err(anyhow!("SQLite CRUD is not implemented yet")),
        };
        let (sql, params) = T::build_delete_by_key(key, style);
        execute(&self.db, &sql, &params).await.map(|_| ())
    }
}

impl<T> Repository<T> for GenericRepository<T> where
    T: Entity + FromRowNamed + Validatable + Persistable + Send + Sync
{
}

async fn execute(db: &Arc<DatabaseRef>, sql: &str, params: &[SqlParam]) -> Result<u64> {
    match db.as_ref() {
        DatabaseRef::Sqlite(_) => anyhow::bail!("SQLite CRUD is not implemented yet"),
        DatabaseRef::Mssql(conn) => {
            let mut guard = conn.lock().await;
            let mut boxed: Vec<Box<dyn tiberius::ToSql + Send + Sync>> = Vec::new();
            for p in params {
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
            #[cfg(test)]
            tx001_bridge::driver_boundary(None);
            let res = guard.execute(sql, &refs[..]).await?;
            let total = res.total();
            #[cfg(test)]
            tx001_bridge::driver_boundary(Some(total));
            Ok(total)
        }
        DatabaseRef::Postgres(pg) => {
            let mut boxed: Vec<Box<dyn tokio_postgres::types::ToSql + Send + Sync>> = Vec::new();
            for p in params {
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
            #[cfg(test)]
            tx001_bridge::driver_boundary(None);
            let res = pg.execute(sql, &refs[..]).await?;
            #[cfg(test)]
            tx001_bridge::driver_boundary(Some(res));
            Ok(res)
        }
    }
}

#[cfg(test)]
#[path = "tx001_bridge.rs"]
mod tx001_bridge;
