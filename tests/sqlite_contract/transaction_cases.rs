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

fn scoped_constraint_disposition(error: &anyhow::Error) -> &'static str {
    match (error.downcast_ref::<SqliteInsertError>(), error.to_string().as_str(), error.chain().count()) {
        (Some(SqliteInsertError::ConstraintViolation), "SQLite INSERT constraint violation", 1) => "EXPECTED_CONSTRAINT",
        (Some(SqliteInsertError::Execute), "SQLite INSERT execution failed", 1) => "HISTORICAL_EXECUTE",
        _ => "UNCLASSIFIED",
    }
}

#[tokio::test]
async fn sqlite_repository_transaction_fk_error_rolls_back() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("rollback.sqlite");
    let error = {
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

        // Same connection must still accept valid writes. Use different IDs
        // so an erroneous persisted parent cannot mask the atomicity assertion.
        parents.insert_async(&parent(2)).await?;
        children.insert_async(&child(20, 2)).await?;
        conn.close().await?;
        error
    };
    let conn = open(&path).await?;
    let (parents, children) = rows(&conn).await?;
    conn.close().await?;
    assert_eq!(children, vec![child(20, 2)], "invalid child must not persist; valid control must persist");
    assert_eq!(parents, vec![parent(2), parent(50)],
        "the first transaction insert must be rolled back, not persisted");
    let disposition = scoped_constraint_disposition(&error);
    eprintln!("ERR-02 F01_ROLLBACK_FK {disposition} STATE_RECOVERY_REOPEN_VERIFIED");
    assert_eq!(disposition, "EXPECTED_CONSTRAINT", "ERR-02 F01 expected scoped constraint category");
    Ok(())
}

#[tokio::test]
async fn sqlite_transaction_caught_errors_distinguish_abort_and_implicit_rollback() -> anyhow::Result<()> {
    use rquery_orm::SqliteTransactionError;
    let dir = TempDirectory::new()?;
    let path = dir.0.join("implicit.sqlite");
    let conn = open(&path).await?;
    setup(&conn).await?;
    conn.execute_batch("CREATE TRIGGER abort_scope BEFORE INSERT ON TxParents WHEN NEW.Id = 99 BEGIN SELECT RAISE(ROLLBACK, 'private'); END;").await?;
    conn.execute_batch("CREATE UNIQUE INDEX TxParentsNameUnique ON TxParents(Name);").await?;
    let (fk_error, primary_error, unique_error) = conn.transaction(|tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(1)).await?;
        let fk_error = tx.repository::<Child>().insert_async(&child(10, 999)).await.unwrap_err();
        let primary_error = tx.repository::<Parent>().insert_async(&Parent { id: 1, name: "Duplicate primary key".into() }).await.unwrap_err();
        let unique_error = tx.repository::<Parent>().insert_async(&Parent { id: 4, name: "Parent 1".into() }).await.unwrap_err();
        tx.repository::<Child>().insert_async(&child(10, 1)).await?;
        Ok((fk_error, primary_error, unique_error))
    })).await?;
    let error = conn.transaction(|tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(2)).await?;
        let error = tx.repository::<Parent>().insert_async(&parent(99)).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteInsertError>(), Some(SqliteInsertError::Execute)));
        assert_eq!(error.to_string(), "SQLite INSERT execution failed");
        assert_eq!(error.chain().count(), 1);
        let error = tx.repository::<Parent>().insert_async(&parent(3)).await.unwrap_err();
        assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Inactive)));
        Ok(())
    })).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Inactive)));
    conn.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![parent(1)], vec![child(10, 1)]));
    conn.close().await?;
    // Compare all three intended categories only after both transaction outcomes and reopen.
    let mut accepted = 0;
    for (case, error) in [("F02_CAUGHT_FK", fk_error), ("F03_DUPLICATE_PK", primary_error), ("F04_DUPLICATE_UNIQUE", unique_error)] {
        let disposition = scoped_constraint_disposition(&error);
        if disposition == "EXPECTED_CONSTRAINT" {
            accepted += 1;
        }
        eprintln!("ERR-02 {case} {disposition} STATE_COMMIT_REOPEN_VERIFIED");
    }
    assert_eq!(accepted, 3, "ERR-02 F02-F04 expected scoped constraint categories");
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("callback control error")]
struct CallbackError;

#[tokio::test]
async fn sqlite_transaction_reentry_and_nested_callbacks_fail_promptly() -> anyhow::Result<()> {
    use rquery_orm::SqliteTransactionError;
    let dir = TempDirectory::new()?;
    let path = dir.0.join("reentry.sqlite");
    let conn = open(&path).await?;
    setup(&conn).await?;
    let clone = conn.clone();
    let error = tokio::time::timeout(std::time::Duration::from_secs(5),
        conn.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            let ordinary = GenericRepository::<Parent>::new(DatabaseRef::Sqlite(clone.clone()));
            let error = ordinary.insert_async(&parent(2)).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Reentrant)));
            let error = clone.close().await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Reentrant)));
            let error = clone.transaction(|_| Box::pin(async { Ok(()) })).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Nested)));
            Err::<(), _>(CallbackError.into())
        }))).await?.unwrap_err();
    assert!(error.downcast_ref::<CallbackError>().is_some());
    conn.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![], vec![]));
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_transaction_shared_clone_waits_and_survives_rollback() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("isolation.sqlite");
    let conn = open(&path).await?;
    setup(&conn).await?;
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let clone = conn.clone();
    let transaction = tokio::spawn(async move {
        clone.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            ready_tx.send(()).unwrap();
            release_rx.await?;
            tx.repository::<Child>().insert_async(&child(10, 999)).await?;
            Ok(())
        })).await
    });
    ready_rx.await?;
    let ordinary = GenericRepository::<Parent>::new(DatabaseRef::Sqlite(conn.clone()));
    let value = parent(2);
    let mut write = Box::pin(ordinary.insert_async(&value));
    assert!(futures::poll!(&mut write).is_pending(), "ordinary write entered reserved scope");
    let mut read = Box::pin(rows(&conn));
    assert!(futures::poll!(&mut read).is_pending(), "ordinary read entered reserved scope");
    release_tx.send(()).unwrap();
    let error = transaction.await?.unwrap_err();
    write.await?;
    assert_eq!(read.await?, (vec![parent(2)], vec![]));
    conn.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![parent(2)], vec![]));
    conn.close().await?;
    let disposition = scoped_constraint_disposition(&error);
    eprintln!("ERR-02 F05_WAITER_FK {disposition} STATE_WAITERS_REOPEN_VERIFIED");
    assert_eq!(disposition, "EXPECTED_CONSTRAINT", "ERR-02 F05 expected scoped constraint category");
    Ok(())
}

#[tokio::test]
async fn sqlite_transaction_cancel_before_commit_and_unwind_release_safely() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("cancel.sqlite");
    let conn = open(&path).await?;
    setup(&conn).await?;
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let clone = conn.clone();
    let task = tokio::spawn(async move {
        clone.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            ready_tx.send(()).unwrap();
            std::future::pending::<anyhow::Result<()>>().await
        })).await
    });
    ready_rx.await?;
    let ordinary = GenericRepository::<Parent>::new(DatabaseRef::Sqlite(conn.clone()));
    let value = parent(2);
    let mut write = Box::pin(ordinary.insert_async(&value));
    assert!(futures::poll!(&mut write).is_pending());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    tokio::time::timeout(std::time::Duration::from_secs(5), write).await??;
    let clone = conn.clone();
    let task = tokio::spawn(async move {
        clone.transaction(|tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(3)).await?;
            panic!("intentional callback unwind");
            #[allow(unreachable_code)]
            Ok::<(), anyhow::Error>(())
        })).await
    });
    assert!(task.await.unwrap_err().is_panic());
    tokio::time::timeout(std::time::Duration::from_secs(5), ordinary.insert_async(&parent(4))).await??;
    conn.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![parent(2), parent(4)], vec![]));
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_transaction_commit_failure_rolls_back_and_reuses_connection() -> anyhow::Result<()> {
    use rquery_orm::SqliteTransactionError;
    let dir = TempDirectory::new()?;
    let path = dir.0.join("commit_failure.sqlite");
    let conn = open(&path).await?;
    conn.execute_batch("CREATE TABLE TxParents (Id INTEGER PRIMARY KEY, Name TEXT NOT NULL);
        CREATE TABLE TxChildren (Id INTEGER PRIMARY KEY, ParentId INTEGER NOT NULL REFERENCES TxParents(Id) DEFERRABLE INITIALLY DEFERRED, Name TEXT NOT NULL);").await?;
    let error = conn.transaction(|tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(1)).await?;
        tx.repository::<Child>().insert_async(&child(10, 999)).await?;
        Ok(())
    })).await.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Commit(Some(rusqlite::ErrorCode::ConstraintViolation)))));
    conn.transaction(|tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(2)).await?;
        tx.repository::<Child>().insert_async(&child(20, 2)).await?;
        Ok(())
    })).await?;
    conn.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![parent(2)], vec![child(20, 2)]));
    conn.close().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_transaction_distinct_connections_report_bounded_contention() -> anyhow::Result<()> {
    use rquery_orm::SqliteTransactionError;
    let dir = TempDirectory::new()?;
    let path = dir.0.join("contention.sqlite");
    let conn = open(&path).await?;
    setup(&conn).await?;
    let other = open(&path).await?;
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        conn.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            ready_tx.send(()).unwrap();
            release_rx.await?;
            Ok(())
        })).await
    });
    ready_rx.await?;
    let error = tokio::time::timeout(std::time::Duration::from_secs(8),
        other.transaction(|_| Box::pin(async { panic!("busy BEGIN must not invoke callback"); #[allow(unreachable_code)] Ok::<(), anyhow::Error>(()) }))
    ).await?.unwrap_err();
    assert!(matches!(error.downcast_ref::<SqliteTransactionError>(), Some(SqliteTransactionError::Begin(Some(rusqlite::ErrorCode::DatabaseBusy)))));
    release_tx.send(()).unwrap();
    task.await??;
    other.transaction(|tx| Box::pin(async move {
        tx.repository::<Parent>().insert_async(&parent(2)).await?;
        Ok(())
    })).await?;
    other.close().await?;
    let conn = open(&path).await?;
    assert_eq!(rows(&conn).await?, (vec![parent(1), parent(2)], vec![]));
    conn.close().await?;
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "pragma_busy_timeout", sqlite)]
struct BusyTimeout {
    #[key(name = "timeout")]
    milliseconds: i32,
}

async fn busy_timeout_ms(conn: &Arc<SqliteConnection>) -> anyhow::Result<i32> {
    let repo = GenericRepository::<BusyTimeout>::new(DatabaseRef::Sqlite(conn.clone()));
    let rows = repo.Select().to_list_async().await?;
    anyhow::ensure!(rows.len() == 1, "expected one busy_timeout row");
    Ok(rows[0].milliseconds)
}

#[tokio::test]
async fn sqlite_busy_timeout_is_per_connection_and_resets_on_reopen() -> anyhow::Result<()> {
    let dir = TempDirectory::new()?;
    let path = dir.0.join("busy-timeout.sqlite");
    let holder = open(&path).await?;
    setup(&holder).await?;
    let contender = open(&path).await?;

    assert_eq!(busy_timeout_ms(&holder).await?, 2000);
    assert_eq!(busy_timeout_ms(&contender).await?, 2000);
    contender.execute_batch("PRAGMA busy_timeout = 120;").await?;
    assert_eq!(busy_timeout_ms(&contender).await?, 120);
    assert_eq!(busy_timeout_ms(&holder).await?, 2000);

    contender.execute_batch("PRAGMA busy_timeout = 0;").await?;
    assert_eq!(busy_timeout_ms(&contender).await?, 0);
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let writer = tokio::spawn(async move {
        holder.transaction(move |tx| Box::pin(async move {
            tx.repository::<Parent>().insert_async(&parent(1)).await?;
            ready_tx.send(()).map_err(|_| anyhow::anyhow!("contender stopped"))?;
            release_rx.await?;
            Ok(())
        })).await?;
        holder.close().await
    });

    ready_rx.await?;
    let attempt = contender.execute_batch("INSERT INTO TxParents VALUES (2, 'Parent 2');").await;
    release_tx.send(()).map_err(|_| anyhow::anyhow!("writer stopped"))?;
    writer.await??;
    let failed = attempt.unwrap_err();
    assert!(matches!(
        failed.downcast_ref::<rusqlite::Error>(),
        Some(rusqlite::Error::SqliteFailure(code, _))
            if code.code == rusqlite::ErrorCode::DatabaseBusy
    ));
    assert_eq!(rows(&contender).await?, (vec![parent(1)], vec![]));
    contender.execute_batch("INSERT INTO TxParents VALUES (2, 'Parent 2');").await?;
    contender.close().await?;

    let reopened = open(&path).await?;
    assert_eq!(busy_timeout_ms(&reopened).await?, 2000);
    assert_eq!(rows(&reopened).await?, (vec![parent(1), parent(2)], vec![]));
    reopened.close().await?;
    Ok(())
}
