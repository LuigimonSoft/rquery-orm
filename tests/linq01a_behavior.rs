use rquery_orm::{Entity, Projection, Query, SqlDialect};
#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe", sqlite)]
struct Probe {
    #[key(name = "ProbeId")] id: i32,
    #[column(name = "DisplayName")] name: String,
    #[column(name = "OptionalName")] optional: Option<String>,
    #[column(name = "Large")] large: i64,
    #[column(name = "Flag")] flag: bool,
    #[column(name = "OptionalId")] optional_id: Option<i32>,
    #[column(name = "OptionalLarge")] optional_large: Option<i64>,
    #[column(name = "OptionalFlag")] optional_flag: Option<bool>,
}

use rquery_orm::{condition, col, val, JoinType, SqlParam, connect_sqlite, DatabaseRef, GenericRepository, QueryExecutor};
use rquery_orm::query::{OrderColumns, ProjectionError};
use std::sync::Arc;

#[derive(Projection, Debug, PartialEq)]
#[projection(entity = Probe)]
struct View {
    #[projection(source = name)] title: String,
    id: i32,
    #[projection(source = optional)] nickname: Option<String>,
}
#[derive(Projection, Debug, PartialEq)]
#[projection(entity = Probe)]
struct All {
    id: i32, name: String, optional: Option<String>, large: i64, flag: bool,
    optional_id: Option<i32>, optional_large: Option<i64>, optional_flag: Option<bool>,
}
fn query(dialect: SqlDialect) -> Query<Probe> { Query::with_dialect("ProjectionProbe", dialect) }

#[test]
fn s01_s03_exact_rendering() -> anyhow::Result<()> {
    let cases = [
        (SqlDialect::Mssql, "SELECT TOP(2) ProjectionProbe.DisplayName AS rq_proj_0, ProjectionProbe.ProbeId AS rq_proj_1, ProjectionProbe.OptionalName AS rq_proj_2 FROM ProjectionProbe WHERE (ProjectionProbe.Flag = @P1) AND (ProjectionProbe.ProbeId > @P2) ORDER BY ProjectionProbe.Large DESC, ProjectionProbe.ProbeId ASC"),
        (SqlDialect::Postgres, "SELECT ProjectionProbe.DisplayName AS rq_proj_0, ProjectionProbe.ProbeId AS rq_proj_1, ProjectionProbe.OptionalName AS rq_proj_2 FROM ProjectionProbe WHERE (ProjectionProbe.Flag = $1) AND (ProjectionProbe.ProbeId > $2) ORDER BY ProjectionProbe.Large DESC, ProjectionProbe.ProbeId ASC LIMIT 2"),
        (SqlDialect::Sqlite, "SELECT ProjectionProbe.DisplayName AS rq_proj_0, ProjectionProbe.ProbeId AS rq_proj_1, ProjectionProbe.OptionalName AS rq_proj_2 FROM ProjectionProbe WHERE (ProjectionProbe.Flag = ?1) AND (ProjectionProbe.ProbeId > ?2) ORDER BY ProjectionProbe.Large DESC, ProjectionProbe.ProbeId ASC LIMIT 2"),
    ];
    for (dialect, expected) in cases {
        let (actual, params) = query(dialect)
            .Where(condition!(Probe::flag == true))
            .Where(col!("ProjectionProbe.ProbeId").gt(val!(0)))
            .OrderByDesc(Probe::columns().large)?
            .ThenByAsc(Probe::columns().id)?
            .Top(2).Select::<View>()?.try_to_sql()?;
        assert_eq!(actual, expected);
        assert_eq!(params, vec![SqlParam::Bool(true), SqlParam::I32(0)]);
    }
    Ok(())
}

#[test]
fn s04_s06_no_order_or_limit_legacy_and_zero() -> anyhow::Result<()> {
    let selected = "SELECT ProjectionProbe.DisplayName AS rq_proj_0, ProjectionProbe.ProbeId AS rq_proj_1, ProjectionProbe.OptionalName AS rq_proj_2 FROM ProjectionProbe";
    for dialect in [SqlDialect::Mssql, SqlDialect::Postgres, SqlDialect::Sqlite] {
        assert_eq!(query(dialect).try_to_sql()?.0, "SELECT * FROM ProjectionProbe");
        assert_eq!(query(dialect).Select::<View>()?.try_to_sql()?, (selected.into(), vec![]));
        let expected = match dialect {
            SqlDialect::Mssql => selected.replacen("SELECT ", "SELECT TOP(0) ", 1),
            _ => format!("{selected} LIMIT 0"),
        };
        assert_eq!(query(dialect).Top(0).Select::<View>()?.try_to_sql()?, (expected, vec![]));
    }
    Ok(())
}

#[test]
fn s07_negative_limit() {
    assert!(matches!(query(SqlDialect::Sqlite).Top(-1).Select::<View>(), Err(ProjectionError::NegativeLimit)));
}
#[test]
fn s08_s10_table_join_raw_order() {
    assert!(matches!(Query::<Probe>::with_dialect("Other", SqlDialect::Sqlite).Select::<View>(), Err(ProjectionError::TableMismatch)));
    let join = || query(SqlDialect::Sqlite).Join(JoinType::Inner, "Other", col!("ProjectionProbe.ProbeId").eq(col!("Other.ProbeId")));
    assert!(matches!(join().Select::<View>(), Err(ProjectionError::UnsupportedJoin)));
    assert!(matches!(query(SqlDialect::Sqlite).OrderBy("ProjectionProbe.ProbeId ASC").Select::<View>(), Err(ProjectionError::RawOrderUnsupported)));
    assert!(matches!(join().OrderBy("ProjectionProbe.ProbeId ASC").Top(-1).Select::<View>(), Err(ProjectionError::UnsupportedJoin)));
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch(include_str!("linq01a_fixtures/sqlite.sql")).await?;
    Ok(db)
}

#[tokio::test]
async fn b01_subset_rename_filter_unselected_order_limit() -> anyhow::Result<()> {
    let repo = GenericRepository::<Probe>::new(fixture().await?);
    let rows = repo.Select().Where(condition!(Probe::flag == true))
        .OrderByDesc(Probe::columns().large)?.ThenByAsc(Probe::columns().id)?
        .Top(2).Select::<View>()?.to_list_async().await?;
    assert_eq!(rows, vec![
        View { title: "Cara".into(), id: 3, nickname: None },
        View { title: "Ana".into(), id: 1, nickname: Some("A".into()) },
    ]);
    Ok(())
}

#[tokio::test]
async fn b02_all_allowed_types_owned_and_null() -> anyhow::Result<()> {
    let repo = GenericRepository::<Probe>::new(fixture().await?);
    let rows = repo.Select().OrderByAsc(Probe::columns().id)?
        .Top(2).Select::<All>()?.to_list_async().await?;
    drop(repo);
    assert_eq!(rows, vec![
        All { id:1, name:"Ana".into(), optional:Some("A".into()), large:3000000001, flag:true, optional_id:Some(11), optional_large:Some(4000000001), optional_flag:Some(false) },
        All { id:2, name:"Beto".into(), optional:None, large:-3000000001, flag:false, optional_id:None, optional_large:None, optional_flag:None },
    ]);
    Ok(())
}

#[tokio::test]
async fn b03_b04_b05_single_empty_and_zero() -> anyhow::Result<()> {
    let repo = GenericRepository::<Probe>::new(fixture().await?);
    let first = repo.Select().OrderByDesc(Probe::columns().id)?.Select::<View>()?.to_single_async().await?;
    assert_eq!(first, Some(View { title:"Cara".into(), id:3, nickname:None }));
    let clamped = repo.Select().OrderByDesc(Probe::columns().id)?.Top(3).Select::<View>()?.to_single_async().await?;
    assert_eq!(clamped, Some(View { title:"Cara".into(), id:3, nickname:None }));
    let missing = || repo.Select().Where(condition!(Probe::id == 99));
    assert!(missing().Select::<View>()?.to_list_async().await?.is_empty());
    assert!(missing().Select::<View>()?.to_single_async().await?.is_none());
    assert!(repo.Select().Top(0).Select::<View>()?.to_single_async().await?.is_none());
    assert!(repo.Select().Top(0).Select::<View>()?.to_list_async().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn b06_b07_required_null_and_type_failure_abort_list() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO ProjectionProbe VALUES (4,NULL,NULL,0,1,NULL,NULL,NULL); INSERT INTO ProjectionProbe VALUES (5,99,NULL,0,1,NULL,NULL,NULL);").await?;
    let repo = GenericRepository::<Probe>::new(db);
    let required = repo.Select().Where(col!("ProjectionProbe.ProbeId").lt(val!(5))).OrderByAsc(Probe::columns().id)?
        .Select::<View>()?.to_list_async().await;
    assert!(matches!(required, Err(ProjectionError::UnexpectedNull)), "required NULL must abort entire list");
    let invalid = repo.Select().Where(condition!(Probe::id == 5)).Select::<View>()?.to_list_async().await;
    assert!(matches!(invalid, Err(ProjectionError::TypeMismatch)), "invalid source value must not be coerced");
    Ok(())
}

#[tokio::test]
async fn b09_b10_backend_and_missing_db_before_top_zero() -> anyhow::Result<()> {
    assert!(matches!(query(SqlDialect::Sqlite).Top(0).Select::<View>()?.to_list_async().await,Err(ProjectionError::MissingDatabase)));
    let db = Arc::new(fixture().await?);
    assert!(matches!(query(SqlDialect::Postgres).with_db(db).Top(0).Select::<View>()?.to_single_async().await,Err(ProjectionError::BackendMismatch)));
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct ServerOnly {
    #[key(name = "ProbeId")] id: i32,
}
#[derive(Projection, Debug)]
#[projection(entity = ServerOnly)]
struct ServerView { id: i32 }

#[tokio::test]
async fn b11_sqlite_opt_in_before_top_zero() -> anyhow::Result<()> {
    let q = Query::<ServerOnly>::with_dialect("ProjectionProbe", SqlDialect::Sqlite)
        .with_db(Arc::new(fixture().await?));
    assert!(matches!(q.Top(0).Select::<ServerView>()?.to_list_async().await,Err(ProjectionError::MappingNotEnabled)));
    Ok(())
}

#[tokio::test]
async fn b12_zero_no_driver_query_after_validation() -> anyhow::Result<()> {
    // Valid connection with no ProjectionProbe table: querying would fail.
    let db = Arc::new(connect_sqlite(":memory:").await?);
    assert!(query(SqlDialect::Sqlite).with_db(db.clone()).Top(0)
        .Select::<View>()?.to_list_async().await?.is_empty());
    assert!(query(SqlDialect::Sqlite).with_db(db).Top(0)
        .Select::<View>()?.to_single_async().await?.is_none());
    Ok(())
}

#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct InvalidIdentifier {
    #[key(name = "ProbeId")] id: i32,
    #[column(name = "Display Name")] name: String,
}
#[derive(Projection, Debug)]
#[projection(entity = InvalidIdentifier)]
struct InvalidIdentifierView { name: String }

#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct AmbiguousSource {
    #[key(name = "ProbeId")] id: i32,
    #[column(name = "Code")] first: String,
    #[column(name = "code")] second: String,
}
#[derive(Projection, Debug)]
#[projection(entity = AmbiguousSource)]
struct AmbiguousView { first: String }

#[derive(Entity, Debug)]
#[table(name = "ProjectionProbe")]
struct IgnoredSource {
    #[key(name = "ProbeId")] id: i32,
    #[column(name = "Hidden", ignore)] hidden: String,
}
#[derive(Projection, Debug)]
#[projection(entity = IgnoredSource)]
struct IgnoredView { hidden: String }

#[test]
fn s11_s14_s15_mapped_metadata_rejections() {
    assert!(matches!(Query::<InvalidIdentifier>::with_dialect("ProjectionProbe", SqlDialect::Postgres)
        .Select::<InvalidIdentifierView>(), Err(ProjectionError::UnsupportedIdentifier)));
    assert!(matches!(Query::<AmbiguousSource>::with_dialect("ProjectionProbe", SqlDialect::Postgres)
        .Select::<AmbiguousView>(), Err(ProjectionError::AmbiguousColumn)));
    assert!(matches!(Query::<IgnoredSource>::with_dialect("ProjectionProbe", SqlDialect::Postgres)
        .Select::<IgnoredView>(), Err(ProjectionError::IgnoredColumn)));
}

#[derive(Projection, Debug, PartialEq)]
#[projection(entity = Probe)]
struct IdOnly { id: i32 }

#[tokio::test]
async fn b01_invalid_unselected_value_is_not_materialized_and_single_clamps() -> anyhow::Result<()> {
    let db=fixture().await?;
    let DatabaseRef::Sqlite(conn)=&db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("INSERT INTO ProjectionProbe VALUES (4,99,NULL,0,1,NULL,NULL,NULL);").await?;
    let repo=GenericRepository::<Probe>::new(db);
    assert_eq!(repo.Select().Where(condition!(Probe::id == 4)).Select::<IdOnly>()?.to_list_async().await?,vec![IdOnly{id:4}]);
    let first=repo.Select().Where(col!("ProjectionProbe.ProbeId").gt(val!(2)))
        .OrderByAsc(Probe::columns().id)?.Top(4).Select::<View>()?.to_single_async().await?;
    assert_eq!(first,Some(View{title:"Cara".into(),id:3,nickname:None}));
    Ok(())
}

struct EmptyBridge;
struct UnknownBridge;
struct DuplicateBridge;
macro_rules! bridge {
    ($name:ident,$cols:expr) => {
        impl rquery_orm::Projection for $name {
            type Entity=Probe;
            fn __columns()->Vec<rquery_orm::query::OrderColumn<Probe>> { $cols }
            fn __decode(_: &rquery_orm::query::ProjectionRow<'_>)->Result<Self,ProjectionError> {
                Err(ProjectionError::NativeRead)
            }
        }
    };
}
bridge!(EmptyBridge,vec![]);
bridge!(UnknownBridge,vec![rquery_orm::query::OrderColumn::__from_mapped_name("Missing")]);
bridge!(DuplicateBridge,vec![Probe::columns().id,Probe::columns().id]);
#[test]
fn s12_s13_s16_checked_metadata_bridge() {
    assert!(matches!(query(SqlDialect::Sqlite).Select::<EmptyBridge>(),Err(ProjectionError::EmptyProjection)));
    assert!(matches!(query(SqlDialect::Sqlite).Select::<UnknownBridge>(),Err(ProjectionError::UnknownColumn)));
    assert!(matches!(query(SqlDialect::Sqlite).Select::<DuplicateBridge>(),Err(ProjectionError::DuplicateColumn)));
}
