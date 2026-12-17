use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "UpdateRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Name")]
    name: String,
    #[column(name = "Quantity")]
    quantity: i64,
    #[column(name = "Active")]
    active: bool,
    #[column(name = "Note", allow_null)]
    note: Option<String>,
}

fn first() -> Record {
    Record { id: 7, name: "First".into(), quantity: 3, active: true, note: Some("original".into()) }
}

fn second() -> Record {
    Record { id: 17, name: "Second".into(), quantity: 9, active: false, note: None }
}

async fn fixture() -> anyhow::Result<GenericRepository<Record>> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Trusted constant setup only. All updates under test use Crud.
    conn.execute_batch("
        CREATE TABLE UpdateRecords (
            Id INTEGER PRIMARY KEY NOT NULL,
            Name TEXT NOT NULL,
            Quantity INTEGER NOT NULL,
            Active INTEGER NOT NULL CHECK (Active IN (0, 1)),
            Note TEXT
        ) WITHOUT ROWID;
        INSERT INTO UpdateRecords VALUES (7, 'First', 3, 1, 'original'), (17, 'Second', 9, 0, NULL);
        CREATE TRIGGER preserve_key BEFORE UPDATE OF Id ON UpdateRecords
        BEGIN SELECT RAISE(ABORT, 'key must not be assigned'); END;
    ").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_update_changes_only_matching_row_and_never_assigns_key() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let changed = Record { id: 7, name: "O'Connor".into(), quantity: 9_000_000_001,
        active: false, note: None };
    repo.update_async(&changed).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, Some(changed));
    assert_eq!(repo.get_by_key_async(SqlParam::I32(17)).await?, Some(second()));
    let rows = repo.Select().OrderBy("Id").to_list_async().await?;
    assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), vec![7, 17]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let missing = Record { id: 99, name: "Missing".into(), quantity: 12,
        active: true, note: Some("new".into()) };
    repo.update_async(&missing).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(99)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    Ok(())
}

#[tokio::test]
async fn sqlite_update_same_values_is_successful() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.update_async(&first()).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, vec![first(), second()]);
    Ok(())
}
