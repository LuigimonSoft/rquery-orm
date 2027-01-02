use rquery_orm::{Entity, Query, SqlDialect};

#[derive(Entity, Debug)]
#[table(name = "CountProbe", sqlite)]
struct Probe {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Bucket")]
    bucket: i32,
    #[column(name = "Label", allow_null)]
    label: Option<String>,
    #[column(name = "Flag")]
    flag: bool,
}

use rquery_orm::{AggregateError, condition, connect_sqlite, DatabaseRef, GenericRepository, QueryExecutor, JoinType, col};
use rquery_orm::query::OrderColumns;
use std::sync::Arc;

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CountProbe (Id INTEGER PRIMARY KEY, Bucket INTEGER NOT NULL, Label TEXT, Flag INTEGER NOT NULL); INSERT INTO CountProbe VALUES (40,2,NULL,1),(10,1,'A',1),(30,1,NULL,0),(20,2,'B',0),(50,1,'C',1);").await?;
    Ok(db)
}

#[tokio::test]
async fn b01_b02_count_any_real_rows_including_null() -> anyhow::Result<()> {
    let repo = GenericRepository::<Probe>::new(fixture().await?);
    let count: i64 = repo.Select().CountAsync().await?;
    assert_eq!(count, 5);
    assert_eq!(repo.Select().Where(condition!(Probe::bucket == 1)).CountAsync().await?, 3);
    assert_eq!(repo.Select().Where(condition!(Probe::bucket == 1)).Where(condition!(Probe::flag == true)).CountAsync().await?, 2);
    assert_eq!(repo.Select().Where(condition!(Probe::bucket == 99)).CountAsync().await?, 0);
    let any: bool = repo.Select().Where(condition!(Probe::bucket == 1)).AnyAsync().await?;
    assert!(any);
    assert!(!repo.Select().Where(condition!(Probe::bucket == 99)).AnyAsync().await?);
    Ok(())
}

#[tokio::test]
async fn b03_b04_top_and_typed_order_cardinality() -> anyhow::Result<()> {
    let repo = GenericRepository::<Probe>::new(fixture().await?);
    let query = || repo.Select().Where(condition!(Probe::bucket == 1));
    assert_eq!(query().Top(2).CountAsync().await?, 2);
    assert_eq!(query().Top(9).CountAsync().await?, 3);
    assert_eq!(query().Top(0).CountAsync().await?, 0);
    assert!(query().Top(1).AnyAsync().await?);
    assert!(!query().Top(0).AnyAsync().await?);
    assert_eq!(query().OrderByDesc(Probe::columns().id)?.Top(2).CountAsync().await?, 2);
    assert!(query().OrderByAsc(Probe::columns().id)?.Top(1).AnyAsync().await?);
    Ok(())
}

#[tokio::test]
async fn b05_invalid_plan_db_and_zero_precedence() -> anyhow::Result<()> {
    let detached = || Query::<Probe>::with_dialect("CountProbe", SqlDialect::Sqlite);
    assert_eq!(detached().Top(-1).CountAsync().await, Err(AggregateError::NegativeLimit));
    assert_eq!(detached().Top(-1).AnyAsync().await, Err(AggregateError::NegativeLimit));
    assert_eq!(detached().Top(0).CountAsync().await, Err(AggregateError::MissingDatabase));
    assert_eq!(detached().Top(0).AnyAsync().await, Err(AggregateError::MissingDatabase));
    let db = Arc::new(connect_sqlite(":memory:").await?);
    let q = || detached().with_db(db.clone());
    assert_eq!(q().Top(0).CountAsync().await?, 0);
    assert!(!q().Top(0).AnyAsync().await?);
    assert_eq!(q().OrderBy("CountProbe.Id").Top(0).CountAsync().await, Err(AggregateError::RawOrderUnsupported));
    assert_eq!(q().Join(JoinType::Inner, "Other", col!("CountProbe.Id").eq(col!("Other.Id"))).Top(0).AnyAsync().await, Err(AggregateError::UnsupportedJoin));
    assert_eq!(Query::<Probe>::with_dialect("countprobe", SqlDialect::Sqlite).with_db(db.clone()).Top(0).CountAsync().await, Err(AggregateError::TableMismatch));
    assert_eq!(Query::<Probe>::with_dialect("CountProbe", SqlDialect::Postgres).with_db(db.clone()).Top(0).AnyAsync().await, Err(AggregateError::BackendMismatch));
    assert_eq!(Query::<Probe>::with_dialect("CountProbe", SqlDialect::Mssql).with_db(db.clone()).Top(0).CountAsync().await, Err(AggregateError::BackendMismatch));
    assert_eq!(q().CountAsync().await, Err(AggregateError::NativeRead));
    assert_eq!(q().AnyAsync().await, Err(AggregateError::NativeRead));
    assert_eq!(q().OrderBy("CountProbe.Id").Top(-1).CountAsync().await, Err(AggregateError::NegativeLimit));
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "CountProbe")]
struct ServerOnly { #[key(name = "Id")] id: i32 }

#[tokio::test]
async fn b06_sqlite_opt_in_before_zero() -> anyhow::Result<()> {
    let db = Arc::new(connect_sqlite(":memory:").await?);
    let q = || Query::<ServerOnly>::with_dialect("CountProbe", SqlDialect::Sqlite).with_db(db.clone()).Top(0);
    assert_eq!(q().CountAsync().await, Err(AggregateError::MappingNotEnabled));
    assert_eq!(q().AnyAsync().await, Err(AggregateError::MappingNotEnabled));
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "CountProbe", sqlite)]
struct WrongMapping {
    #[key(name = "Id")] id: i32,
    #[column(name = "Label")] label: i64,
}

#[tokio::test]
async fn b07_scalar_does_not_materialize_entity() -> anyhow::Result<()> {
    let db = Arc::new(fixture().await?);
    let q = || Query::<WrongMapping>::with_dialect("CountProbe", SqlDialect::Sqlite)
        .with_db(db.clone()).Where(condition!(WrongMapping::id == 10));
    assert!(q().to_list_async().await.is_err());
    assert_eq!(q().CountAsync().await?, 1);
    assert!(q().AnyAsync().await?);
    Ok(())
}
