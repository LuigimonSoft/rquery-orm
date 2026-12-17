use rquery_orm::{connect_sqlite, Crud, DatabaseRef, Entity, GenericRepository, QueryExecutor, SqlParam};

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteRecords", sqlite)]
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
    conn.execute_batch("CREATE TABLE EntityDeleteRecords (Id INTEGER PRIMARY KEY NOT NULL, Label TEXT NOT NULL, Quantity INTEGER NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteRecords VALUES (7, 'First', 3), (17, 'Second', 9), (71, 'Third', 12);").await?;
    Ok(GenericRepository::new(db))
}

#[tokio::test]
async fn sqlite_delete_entity_uses_key_only_and_preserves_siblings() -> anyhow::Result<()> {
    let repo = fixture().await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    let target = Record { id: 7, label: "Old label".into(), quantity: 42 };
    repo.delete_by_entity_async(&target).await?;
    assert_eq!(repo.get_by_key_async(SqlParam::I32(7)).await?, None);
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_missing_key_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    repo.delete_by_entity_async(&Record { id: 99, label: "Missing".into(), quantity: 12 }).await?;
    assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, all_rows());
    Ok(())
}

#[tokio::test]
async fn sqlite_delete_entity_repeated_delete_is_successful_noop() -> anyhow::Result<()> {
    let repo = fixture().await?;
    let target = Record { id: 7, label: "First".into(), quantity: 3 };
    for _ in 0..2 {
        repo.delete_by_entity_async(&target).await?;
        assert_eq!(repo.Select().OrderBy("Id").to_list_async().await?, siblings());
    }
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteTexts", sqlite)]
struct TextRecord {
    #[key(name = "Code")]
    code: String,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_entity_text_key_respects_binary_equality() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteTexts (Code TEXT PRIMARY KEY COLLATE BINARY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteTexts VALUES ('O''Connor', 'Target'), ('o''connor', 'Sibling');").await?;
    let repo = GenericRepository::<TextRecord>::new(db);
    repo.delete_by_entity_async(&TextRecord { code: "O'Connor".into(), label: "Old label".into() }).await?;
    assert_eq!(repo.Select().to_list_async().await?, vec![TextRecord { code: "o'connor".into(), label: "Sibling".into() }]);
    Ok(())
}

#[derive(Entity, Debug, PartialEq)]
#[table(name = "EntityDeleteGuids", sqlite)]
struct GuidRecord {
    #[key(name = "Id")]
    id: uuid::Uuid,
    #[column(name = "Label")]
    label: String,
}

#[tokio::test]
async fn sqlite_delete_entity_uuid_key_preserves_sibling() -> anyhow::Result<()> {
    let db = connect_sqlite(":memory:").await?;
    let DatabaseRef::Sqlite(conn) = &db else { anyhow::bail!("expected SQLite"); };
    conn.execute_batch("CREATE TABLE EntityDeleteGuids (Id TEXT PRIMARY KEY, Label TEXT NOT NULL) WITHOUT ROWID;
        INSERT INTO EntityDeleteGuids VALUES ('12345678-1234-5678-9abc-def012345678', 'Target'), ('00000000-0000-0000-0000-000000000002', 'Sibling');").await?;
    let repo = GenericRepository::<GuidRecord>::new(db);
    repo.delete_by_entity_async(&GuidRecord { id: uuid::Uuid::parse_str("12345678-1234-5678-9abc-def012345678")?, label: "Old label".into() }).await?;
    assert_eq!(repo.Select().to_list_async().await?, vec![GuidRecord { id: uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000002")?, label: "Sibling".into() }]);
    Ok(())
}
