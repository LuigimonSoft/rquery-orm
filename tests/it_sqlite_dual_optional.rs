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

// Additive terminal proposed for SQLite: preserve Vec<(T,U)> on the
// existing method and represent the optional right side explicitly.
#[tokio::test]
async fn sqlite_dual_optional_right_distinguishes_absent_and_nullable_fields() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let rows = repo.Select()
        .Join(JoinType::Left, col!("People.GroupId").eq(col!("Groups.Id")))
        .Where(col!("People.Id").le(Expr::Param(SqlParam::I32(2))))
        .OrderBy("People.Id")
        .to_list_optional_right_async().await?;
    assert_eq!(rows, vec![
        (Person { id: 1, name: "Ana".into(), group_id: Some(10) },
         Some(Group { id: 10, name: "North".into(), note: None })),
        (Person { id: 2, name: "Luis".into(), group_id: None }, None),
    ]);
    Ok(())
}

#[tokio::test]
async fn sqlite_dual_optional_right_propagates_malformed_present_row() -> anyhow::Result<()> {
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let error = repo.Select()
        .Join(JoinType::Left, col!("People.GroupId").eq(col!("Groups.Id")))
        .Where(condition!(Person::id == 4))
        .to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::UnexpectedNull { column, .. }) if column == "u_Name"), "{error}");
    Ok(())
}


#[derive(Entity, Debug, PartialEq)]
#[table(name = "CompositeGroups", sqlite)]
struct CompositeGroup {
    #[key(name = "A")]
    a: i32,
    #[key(name = "B")]
    b: i32,
    #[column(name = "Label")]
    label: String,
    #[column(ignore)]
    transient: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Groups")]
struct LegacyGroup {
    #[key(name = "Id")]
    id: i32,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "Groups", sqlite)]
struct KeylessGroup {
    #[column(name = "Name")]
    name: String,
}

#[tokio::test]
async fn sqlite_optional_composite_presence_and_ignored_projection() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE CompositeGroups (A INTEGER, B INTEGER, Label TEXT, MatchId INTEGER);
        INSERT INTO CompositeGroups VALUES (10, 11, 'valid', 1), (20, NULL, 'partial', 3), (NULL, NULL, 'present invalid', 4);").await?;
    let repo = GenericRepository::<(Person, CompositeGroup)>::new(db);
    let query = || repo.Select().Join(JoinType::Left, col!("People.Id").eq(col!("CompositeGroups.MatchId")));
    let rows = query().Where(col!("People.Id").le(Expr::Param(SqlParam::I32(2))))
        .OrderBy("People.Id").to_list_optional_right_async().await?;
    assert_eq!(rows, vec![
        (Person { id: 1, name: "Ana".into(), group_id: Some(10) },
         Some(CompositeGroup { a: 10, b: 11, label: "valid".into(), transient: String::new() })),
        (Person { id: 2, name: "Luis".into(), group_id: None }, None),
    ]);
    let required = query().Where(condition!(Person::id == 1)).to_list_async().await?;
    assert_eq!(required[0].1.transient, "");
    let error = query().Where(condition!(Person::id == 3)).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::PartialEntityKey { table: "CompositeGroups" })));
    let error = query().Where(condition!(Person::id == 4)).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::UnexpectedNull { column, .. }) if column == "u_A"));
    Ok(())
}

#[tokio::test]
async fn sqlite_optional_present_nullable_single_key_is_not_absent() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE NullableGroups (Id TEXT PRIMARY KEY, Name TEXT NOT NULL);
        INSERT INTO NullableGroups VALUES (NULL, 'Ana');").await?;
    #[derive(Entity, Debug, PartialEq)]
    #[table(name = "NullableGroups", sqlite)]
    struct NullableGroup {
        #[key(name = "Id")]
        id: String,
        #[column(name = "Name")]
        name: String,
    }
    let repo = GenericRepository::<(Person, NullableGroup)>::new(db);
    let query = || repo.Select().Join(JoinType::Left, col!("People.Name").eq(col!("NullableGroups.Name")));
    let missing = query().Where(condition!(Person::id == 2)).to_list_optional_right_async().await?;
    assert_eq!(missing[0].1, None);
    let error = query().Where(condition!(Person::id == 1)).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(),
        Some(SqliteMappingError::UnexpectedNull { column, .. }) if column == "u_Id"));
    Ok(())
}

#[tokio::test]
async fn sqlite_optional_validates_metadata_and_dialect_even_with_zero_limit() -> anyhow::Result<()> {
    use rquery_orm::{DualQuery, DualQueryError, SqlDialect, SqliteQueryError};
    use std::sync::Arc;
    let repo = GenericRepository::<(Person, Group)>::new(fixture().await?);
    let on = || col!("People.GroupId").eq(col!("Groups.Id"));
    let error = repo.Select().Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::MissingJoin)));
    let error = repo.Select().Join(JoinType::Inner, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::OptionalRightRequiresLeftJoin)));
    let error = DualQuery::<Person, Group>::with_dialect(SqlDialect::Postgres)
        .Join(JoinType::Left, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::OptionalRightUnsupported)));
    let legacy = GenericRepository::<(Person, LegacyGroup)>::new(fixture().await?);
    let error = legacy.Select().Join(JoinType::Left, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteQueryError>(), Some(SqliteQueryError::MappingNotEnabled)));
    let keyless = GenericRepository::<(Person, KeylessGroup)>::new(fixture().await?);
    let error = keyless.Select().Join(JoinType::Left, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteMappingError>(), Some(SqliteMappingError::MissingEntityKey { table: "Groups" })));
    let error = DualQuery::<Person, Group>::with_dialect(SqlDialect::Sqlite)
        .Join(JoinType::Left, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::MissingDatabase)));
    let error = DualQuery::<Person, Group>::with_dialect(SqlDialect::Postgres)
        .with_db(Arc::new(fixture().await?)).Join(JoinType::Left, on()).Top(0).to_list_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<DualQueryError>(), Some(DualQueryError::BackendMismatch)));
    for kind in [JoinType::Right, JoinType::Full] {
        let error = repo.Select().Join(kind, on()).Top(0).to_list_optional_right_async().await.unwrap_err();
        assert!(matches!(error.downcast_ref::<rquery_orm::QueryBuildError>(), Some(rquery_orm::QueryBuildError::UnsupportedJoin)));
    }
    let error = repo.Select().Join(JoinType::Left, on()).Top(-1).to_list_optional_right_async().await.unwrap_err();
    assert!(matches!(error.downcast_ref::<rquery_orm::QueryBuildError>(), Some(rquery_orm::QueryBuildError::NegativeLimit)));
    assert!(repo.Select().Join(JoinType::Left, on()).Top(0).to_list_optional_right_async().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite_optional_presence_supports_views_and_without_rowid() -> anyhow::Result<()> {
    let db = fixture().await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE StrictGroups (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL, Note TEXT) WITHOUT ROWID;
        INSERT INTO StrictGroups VALUES (10, 'North', NULL);
        CREATE VIEW GroupView AS SELECT Id, Name, Note FROM StrictGroups;").await?;
    #[derive(Entity, Debug, PartialEq)]
    #[table(name = "GroupView", sqlite)]
    struct GroupView {
        #[key(name = "Id")]
        id: i32,
        #[column(name = "Name")]
        name: String,
        #[column(name = "Note", allow_null)]
        note: Option<String>,
    }
    let repo = GenericRepository::<(Person, GroupView)>::new(db);
    let rows = repo.Select().Join(JoinType::Left, col!("People.GroupId").eq(col!("GroupView.Id")))
        .Where(col!("People.Id").le(Expr::Param(SqlParam::I32(2))))
        .OrderBy("People.Id").to_list_optional_right_async().await?;
    assert_eq!(rows[0].1, Some(GroupView { id: 10, name: "North".into(), note: None }));
    assert_eq!(rows[1].1, None);
    Ok(())
}
