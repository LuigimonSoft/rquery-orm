use rquery_orm::{Entity, Query, SqlDialect};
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
#[test]
fn historical_legacy_reference() -> anyhow::Result<()> {
    let (sql, params) = Query::<Probe>::with_dialect("ProjectionProbe", SqlDialect::Sqlite)
        .try_to_sql()?;
    assert_eq!(sql, "SELECT * FROM ProjectionProbe");
    assert!(params.is_empty());
    Ok(())
}
