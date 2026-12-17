pub mod db;
pub mod infrastructure;
pub mod mapping;
pub mod query;
pub mod repository;
pub mod services;
pub mod sqlite;

pub use db::{connect_mssql, connect_postgres, connect_sqlite, DatabaseRef, DbKind};
pub use infrastructure::generic_repository::GenericRepository;
pub use mapping::{
    ColumnMeta, Entity, FromRowNamed, FromRowWithPrefix, KeyAsGuid, KeyAsInt, KeyAsString,
    KeyMeta, Persistable, RelationMeta, TableMeta, Validatable,
};
pub use query::{DualQuery, Expr, JoinType, PlaceholderStyle, Query, QueryBuildError, SqlDialect, SqlParam, ToParam};
pub use sqlite::{SqliteBatchError, SqliteConnection, SqliteConnectionError};
pub use repository::{Crud, QueryExecutor, Repository};

pub use rquery_orm_macros::Entity; // derive macro
