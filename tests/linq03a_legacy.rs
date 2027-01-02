use rquery_orm::{Entity, Query, SqlDialect};

#[derive(Entity, Debug)]
#[table(name = "CountProbe", sqlite)]
struct Probe {
    #[key(name = "Id")]
    id: i32,
    #[column(name = "Bucket")]
    bucket: i32,
    #[column(name = "Label", allow_null)]
    label: Option<String>,
    #[column(name = "Flag")]
    flag: bool,
}

#[test]
fn historical_legacy_count_shape() -> anyhow::Result<()> {
    let (sql, params) = Query::<Probe>::with_dialect("CountProbe", SqlDialect::Sqlite)
        .Where(rquery_orm::condition!(Probe::bucket == 1))
        .Top(2)
        .try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM CountProbe WHERE (CountProbe.Bucket = ?1) LIMIT 2");
    assert_eq!(params, vec![rquery_orm::SqlParam::I32(1)]);
    Ok(())
}
