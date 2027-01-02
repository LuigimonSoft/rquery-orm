#[cfg(test)]
extern crate self as rquery_orm;

pub mod db;
pub mod infrastructure;
pub mod mapping;
pub mod query;
pub mod repository;
pub mod services;
pub mod sqlite;
pub mod sqlite_mapping;

pub use db::{connect_mssql, connect_postgres, connect_sqlite, DatabaseRef, DbKind};
pub use infrastructure::generic_repository::{EntityValidationError, GenericRepository};
pub use mapping::{
    ColumnMeta, DictionaryKey, DictionaryKeyKind, Entity, FromRowNamed, FromRowWithPrefix, KeyAsGuid, KeyAsInt, KeyAsString,
    KeyMeta, Persistable, RelationMeta, TableMeta, Validatable,
};
pub use query::{AggregateError, DictionaryError, DualQuery, DualQueryError, Expr, JoinType, PlaceholderStyle, Query, QueryBuildError, SqlDialect, SqlParam, ToParam};
pub use sqlite_mapping::{FromSqliteRow, FromSqliteValue, SqliteMappingError, SqliteRow};
pub use sqlite::{SqliteBatchError, SqliteConnection, SqliteConnectionError, SqliteDeleteError, SqliteInsertError, SqliteQueryError, SqliteUpdateError, SqliteTransaction, SqliteTransactionError, SqliteTransactionRepository};
pub use repository::{Crud, QueryExecutor, Repository};

pub use rquery_orm_macros::Entity; // derive macro

pub use query::{Projection, ProjectedQuery};
pub use rquery_orm_macros::Projection;
