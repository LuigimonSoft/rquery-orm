//! Shared finite ordinary Count/Any cases for existing CI PostgreSQL and SQL Server.
use rquery_orm::{AggregateError, Entity, Query, SqlDialect, DatabaseRef, condition, col, JoinType};
use rquery_orm::query::OrderColumns;
use std::sync::Arc;

#[derive(Entity, Debug)]
#[table(name = "CountProbe")]
struct Probe {
    #[key(name = "Id")] id: i32,
    #[column(name = "Bucket")] bucket: i32,
    #[column(name = "Label", allow_null)] label: Option<String>,
    #[column(name = "Flag")] flag: bool,
}
#[derive(Entity, Debug)]
#[table(name = "CountProbe")]
struct WrongMapping {
    #[key(name = "Id")] id: i32,
    #[column(name = "Label")] label: i64,
}
#[derive(Entity, Debug)]
#[table(name = "CountProbeAbsent")]
struct Absent {
    #[key(name = "Id")] id: i32,
}
pub async fn verify(db: DatabaseRef, dialect: SqlDialect) -> anyhow::Result<()> {
    let db = Arc::new(db);
    let q = || Query::<Probe>::with_dialect("CountProbe", dialect).with_db(db.clone());
    let filtered = || q().Where(condition!(Probe::bucket == 1));
    assert_eq!(q().CountAsync().await?, 5);
    assert_eq!(filtered().CountAsync().await?, 3);
    assert_eq!(filtered().Where(condition!(Probe::flag == true)).CountAsync().await?, 2);
    assert_eq!(q().Where(condition!(Probe::bucket == 99)).CountAsync().await?, 0);
    assert!(filtered().AnyAsync().await?);
    assert!(!q().Where(condition!(Probe::bucket == 99)).AnyAsync().await?);
    assert_eq!(filtered().Top(2).CountAsync().await?, 2);
    assert_eq!(filtered().Top(9).CountAsync().await?, 3);
    assert_eq!(filtered().Top(0).CountAsync().await?, 0);
    assert!(filtered().Top(1).AnyAsync().await?);
    assert!(!filtered().Top(0).AnyAsync().await?);
    assert_eq!(filtered().OrderByDesc(Probe::columns().id)?.Top(2).CountAsync().await?, 2);
    assert!(filtered().OrderByAsc(Probe::columns().id)?.Top(1).AnyAsync().await?);
    assert_eq!(q().Top(-1).CountAsync().await, Err(AggregateError::NegativeLimit));
    assert_eq!(q().Top(-1).AnyAsync().await, Err(AggregateError::NegativeLimit));
    assert_eq!(q().OrderBy("CountProbe.Id").Top(0).CountAsync().await, Err(AggregateError::RawOrderUnsupported));
    assert_eq!(q().Join(JoinType::Inner, "Other", col!("CountProbe.Id").eq(col!("Other.Id"))).Top(0).AnyAsync().await, Err(AggregateError::UnsupportedJoin));
    assert_eq!(Query::<Probe>::with_dialect("countprobe", dialect).with_db(db.clone()).Top(0).CountAsync().await, Err(AggregateError::TableMismatch));
    assert_eq!(Query::<Probe>::with_dialect("CountProbe", dialect).Top(0).AnyAsync().await, Err(AggregateError::MissingDatabase));
    let other = if dialect == SqlDialect::Postgres { SqlDialect::Mssql } else { SqlDialect::Postgres };
    assert_eq!(Query::<Probe>::with_dialect("CountProbe", other).with_db(db.clone()).Top(0).AnyAsync().await, Err(AggregateError::BackendMismatch));
    let absent = || Query::<Absent>::with_dialect("CountProbeAbsent", dialect).with_db(db.clone());
    assert_eq!(absent().Top(0).CountAsync().await?, 0);
    assert!(!absent().Top(0).AnyAsync().await?);
    assert_eq!(absent().CountAsync().await, Err(AggregateError::NativeRead));
    assert_eq!(absent().AnyAsync().await, Err(AggregateError::NativeRead));
    let wrong = || Query::<WrongMapping>::with_dialect("CountProbe", dialect)
        .with_db(db.clone()).Where(condition!(WrongMapping::id == 10));
    assert!(wrong().to_list_async().await.is_err());
    assert_eq!(wrong().CountAsync().await?, 1);
    assert!(wrong().AnyAsync().await?);
    Ok(())
}
