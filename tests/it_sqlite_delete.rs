use rquery_orm::{
    connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam,
};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "DeleteRecords", sqlite)]
struct Record {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Label")]
    label: String,
    #[column(name = "Quantity")]
    quantity: i64,
}

fn siblings() -> Vec<Record> {
    vec![
        Record { id: 17, label: "Second".into(), quantity: 9 },
        Record { id: 71, label: "Third".into(), quantity: 12 },
    ]
}

fn all_rows() -> Vec<Record> {
    let mut rows = vec![Record { id: 7, label: "First".into(), quantity: 3 }];
    rows.extend(siblings());
    rows
}

async fn fixture() -> anyhow::Result<GenericRepository<Record>> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    // Constant fixture setup only; all tested deletes use Crud.
    conn.execute_batch("
        CREATE TABLE DeleteRecords (
            Id INTEGER NOT NULL PRIMARY KEY,
            Label TEXT NOT NULL,
            Quantity INTEGER NOT NULL
        ) WITHOUT ROWID;
        INSERT INTO DeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);
    ").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_delete_by_key_removes_only_target_row() -> anyhow::Result<()> {
    let repo = fixture().await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_key_async(SqlParam::I32(99)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_by_key_repeated_delete_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    repo.delete_by_key_async(SqlParam::I32(7)).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "DeleteTexts", sqlite)]
struct TextRecord {
    #[key(name = "Code")]
    code: String,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_by_key_matches_text_with_apostrophe_exactly() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("
        CREATE TABLE DeleteTexts (Code TEXT PRIMARY KEY COLLATE BINARY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO DeleteTexts VALUES ('O''Connor', 'Target'), ('o''connor', 'Sibling'), ('Other', 'Other row');
    ").await?;
    let repo = GenericRepository::<TextRecord>::new(db);
    repo.delete_by_key_async(SqlParam::Text("O'Connor".into())).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::Text("O'Connor".into())).await?, None);
    assert_eq!(repo.Select().OrderBy("Code").to_list_async().await?, vec![
        TextRecord { code: "Other".into(), label: "Other row".into() },
        TextRecord { code: "o'connor".into(), label: "Sibling".into() },
    ]);
    Ok(())
}
