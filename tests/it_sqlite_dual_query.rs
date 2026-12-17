use rquery_orm::{
    col, condition, connect_sqlite, DatabaseRef, Entity, GenericRepository,
    JoinType, SqlParam, Expr, SqliteMappingError,
};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "People", sqlite)]
struct Person {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "GroupId", allow_null)]
    group_id: Option<i32>,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Groups", sqlite)]
struct Group {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}

async fn fixture() -> anyhow::Result<DatabaseRef> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("
        CREATE TABLE People (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL, GroupId INTEGER);
        CREATE TABLE Groups (Id INTEGER PRIMARY KEY, Name TEXT, Note TEXT);
        INSERT INTO People VALUES (1, 'Ana', 10), (2, 'Luis', NULL), (3, 'John', 20), (4, 'Mia', 30);
        INSERT INTO Groups VALUES (10, 'North', NULL), (20, 'South', 'active'), (30, NULL, NULL);
    ").await?;
    Ok(db)
}

#[tokio::test]
async fn sqlite_dual_inner_join_maps_colliding_column_names() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let rows = repo.Select()
        .Join(JoinType::Inner, col!("People.GroupId").eq(col!("Groups.Id")))
        .Where(condition!(Person::id == 1))
        .to_list_async().await?;
    assert_eq!(rows, vec![(
        Person { id: 1, name: "Ana".into(), group_id: Some(10) },
        Group { id: 10, name: "North".into(), note: None },
    )]);
    Ok(())
}

#[tokio::test]
async fn sqlite_dual_parameters_span_join_and_where_with_limit() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let query = repo.Select()
        .Join(JoinType::Inner, col!("People.GroupId").eq(col!("Groups.Id"))
            .and(col!("Groups.Name").eq(Expr::Param(SqlParam::Text("South".into())))))
        .Where(condition!(Person::name == "John"))
        .OrderBy("People.Id DESC").Top(1);
    let (sql, params) = query.to_sql();
    assert!(sql.contains("Groups.Name = ?1"), "{sql}");
    assert!(sql.contains("People.Name = ?2"), "{sql}");
    assert!(sql.ends_with("LIMIT 1"), "{sql}");
    assert_eq!(params, vec![SqlParam::Text("South".into()), SqlParam::Text("John".into())]);
    let rows = query.to_list_async().await?;
    assert_eq!(rows, vec![(
        Person { id: 3, name: "John".into(), group_id: Some(20) },
        Group { id: 20, name: "South".into(), note: Some("active".into()) },
    )]);
    Ok(())
}

#[tokio::test]
async fn sqlite_dual_required_side_rejects_missing_or_malformed_group() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    for (id, column) in [(2, "u_Id"), (4, "u_Name")] {
        let error = repo.Select()
            .Join(JoinType::Left, col!("People.GroupId").eq(col!("Groups.Id")))
            .Where(condition!(Person::id == id))
            .to_list_async().await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
            Some(SqliteMappingError::UnexpectedNull { column: actual, .. }) if actual == column),
            "{error}");
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_dual_rejects_negative_limit_and_unsupported_join() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let negative = repo.Select()
        .Join(JoinType::Inner, col!("People.GroupId").eq(col!("Groups.Id")))
        .Top(-1).to_list_async().await.unwrap_err();
    assert!(matches!(negative.downcast_ref::<rquery_orm::QueryBuildError>(),
        Some(rquery_orm::QueryBuildError::NegativeLimit)));
    for kind in [JoinType::Right, JoinType::Full] {
        let error = repo.Select().Join(kind, col!("People.GroupId").eq(col!("Groups.Id")))
            .to_list_async().await.unwrap_err();
        assert!(matches!(error.downcast_ref::<rquery_orm::QueryBuildError>(),
            Some(rquery_orm::QueryBuildError::UnsupportedJoin)));
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_dual_zero_limit_returns_empty() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    assert!(repo.Select()
        .Join(JoinType::Inner, col!("People.GroupId").eq(col!("Groups.Id")))
        .Top(0).to_list_async().await?.is_empty());
    Ok(())
}

#[test]
fn dual_legacy_sql_and_public_error_enums_remain_compatible() {
    use rquery_orm::{DualQuery, PlaceholderStyle, QueryBuildError, SqliteQueryError};
    // Exhaustive matches intentionally compile against the pre-PR enum variants.
    fn build_error(error: QueryBuildError) -> &'static str {
        match error {
            QueryBuildError::NegativeLimit => "limit",
            QueryBuildError::UnsupportedJoin => "join",
        }
    }
    fn sqlite_error(error: SqliteQueryError) -> &'static str {
        match error {
            SqliteQueryError::MappingNotEnabled => "mapping",
            SqliteQueryError::NotReadOnly => "readonly",
            SqliteQueryError::Prepare => "prepare",
            SqliteQueryError::Execute => "execute",
            SqliteQueryError::Read => "read",
            SqliteQueryError::WorkerUnavailable => "unavailable",
            SqliteQueryError::Worker => "worker",
        }
    }
    assert_eq!(build_error(QueryBuildError::NegativeLimit), "limit");
    assert_eq!(sqlite_error(SqliteQueryError::MappingNotEnabled), "mapping");
    for (style, first, second, prefix, suffix) in [
        (PlaceholderStyle::AtP, "@P1", "@P2", "SELECT TOP(2) ", ""),
        (PlaceholderStyle::Dollar, "$1", "$2", "SELECT ", " LIMIT 2"),
    ] {
        let query = DualQuery::<Person, Group>::new(style)
            .Join(JoinType::Inner, col!("People.GroupId").eq(col!("Groups.Id"))
                .and(col!("Groups.Name").eq(Expr::Param(SqlParam::Text("North".into())))))
            .Where(condition!(Person::id == 1)).Where(condition!(Person::name == "Ana"))
            .OrderBy("People.Id").Top(2);
        let (sql, params) = query.try_to_sql().unwrap();
        assert!(sql.starts_with(prefix), "{sql}");
        assert!(sql.contains(&format!("Groups.Name = {first}")), "{sql}");
        assert!(sql.contains(&format!("People.Id = {second}")), "{sql}");
        assert!(sql.ends_with(suffix), "{sql}");
        assert_eq!(params, vec![SqlParam::Text("North".into()), SqlParam::I32(1), SqlParam::Text("Ana".into())]);
        assert_eq!(query.to_sql(), (sql, params));
    }
}

#[tokio::test]
async fn sqlite_dual_required_validates_before_zero_limit() -> anyhow::Result<()> {
    use rquery_orm::{DualQuery, DualQueryError, SqlDialect, SqliteQueryError};
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let on = || col!("People.GroupId").eq(col!("Groups.Id"));
    let error = repo.Select().Top(0).to_list_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::MissingJoin)));
    let error = DualQuery::<Person, Group>::with_dialect(SqlDialect::Sqlite)
        .Join(JoinType::Inner, on()).Top(0).to_list_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::MissingDatabase)));
    #[derive(Entity, Debug, PartialEq)]
    #[table(name = "People")]
    struct LegacyPerson {
        #[key(name = "Id")]
        id: i32,
    }
    let legacy = GenericRepository::<(LegacyPerson, Group)>::new(fixture().await?);
    let error = legacy.Select().Join(JoinType::Inner, on()).Top(0).to_list_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::MappingNotEnabled)));
    Ok(())
}
