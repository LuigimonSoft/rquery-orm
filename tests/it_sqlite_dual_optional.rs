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

