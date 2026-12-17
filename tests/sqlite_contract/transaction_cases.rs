use super::TempDirectory;
use rquery_orm::{
    connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor,
    SqliteConnection, SqliteInsertError,
};
use std::sync::Arc;

#[derive(Entity, Debug, PartialEq)]
#[table(name = "TxParents", sqlite)]
struct Parent {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "TxChildren", sqlite)]
struct Child {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "ParentId")]
    parent_id: i32,
    #[column(name = "Name")]
    name: String,
}

fn parent(id: i32) -> Parent {
    Parent { id, name: format!("Parent {id}") }
}

fn child(id: i32, parent_id: i32) -> Child {
    Child { id, parent_id, name: "O'Connor".into() }
}

async fn open(path: &std::path::Path) -> anyhow::Result<Arc<SqliteConnection>> {
    let DatabaseRef::Sqlite(conn) = connect_sqlite(path).await? else {
        anyhow::bail!("expected SQLite");
    };
    Ok(conn)
}

async fn setup(conn: &SqliteConnection) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE TxParents (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL);
         CREATE TABLE TxChildren (
             Id INTEGER PRIMARY KEY,
             ParentId INTEGER NOT NULL REFERENCES TxParents(Id),
             Name TEXT NOT NULL
         );",
    ).await
}

async fn rows(conn: &Arc<SqliteConnection>) -> anyhow::Result<(Vec<Parent>, Vec<Child>)> {
    let parents = GenericRepository::<Parent>::new(DatabaseRef::Sqlite(conn.clone()));
    let children = GenericRepository::<Child>::new(DatabaseRef::Sqlite(conn.clone()));
    Ok((
        parents.Select().OrderBy("TxParents.Id").to_list_async().await?,
        children.Select().OrderBy("TxChildren.Id").to_list_async().await?,
    ))
}

#[tokio::test]
async fn sqlite_repository_transaction_commit_persists_after_reopen() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("commit.sqlite");
    {
        let conn = open(&path).await?;
        setup(&conn).await?;
        conn.transaction(|tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            tx.repository::<Child>().insert_async(&child(10, 1)).await?;
            Ok(())
        })).await?;
        conn.close().await?;
    }
    let conn = open(&path).await?;
    let actual = rows(&conn).await?;
    conn.close().await?;
    assert_eq!(actual, (vec![parent(1)], vec![child(10, 1)]));
    Ok(())
}

#[tokio::test]
async fn sqlite_repository_transaction_fk_error_rolls_back() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("rollback.sqlite");
    {
        let conn = open(&path).await?;
        setup(&conn).await?;
        let parents = GenericRepository::<Parent>::new(DatabaseRef::Sqlite(conn.clone()));
        let children = GenericRepository::<Child>::new(DatabaseRef::Sqlite(conn.clone()));
        // A pre-existing committed control must survive rollback.
        parents.insert_async(&parent(50)).await?;

        let error = conn.transaction(|tx| Box::pin(async move {
            // Failure of the first write is a setup failure, not the target RED.
            tx.repository::<Parent>().insert_async(&parent(1)).await
                .expect("parent insert must succeed before the FK violation");
            tx.repository::<Child>().insert_async(&child(10, 999)).await?;
            Ok(())
        })).await.expect_err("the child must violate the physical foreign key");
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::Execute)),
            "expected SQLite execution error, got {error:?}");

        // Same connection must still accept valid writes. Use different IDs
        // so an erroneous persisted parent cannot mask the atomicity assertion.
        parents.insert_async(&parent(2)).await?;
        children.insert_async(&child(20, 2)).await?;
        conn.close().await?;
    }
    let conn = open(&path).await?;
    let (parents, children) = rows(&conn).await?;
    conn.close().await?;
    assert_eq!(children, vec![child(20, 2)], "invalid child must not persist; valid control must persist");
    assert_eq!(parents, vec![parent(2), parent(50)],
        "the first transaction insert must be rolled back, not persisted");
    Ok(())
}
