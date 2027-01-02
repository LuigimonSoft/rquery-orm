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

async fn reference() -> anyhow::Result<()> {
    let query = Query::<Probe>::with_dialect("CountProbe", SqlDialect::Sqlite);
    let _: i64 = query.CountAsync().await?;
    Ok(())
}

fn main() {}
