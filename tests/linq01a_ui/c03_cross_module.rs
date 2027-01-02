use rquery_orm::{Entity, Projection, Query, SqlDialect};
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
mod inner {
    use super::*;
    #[derive(Entity, Debug)]
    #[table(name = "PublicProbe")]
    pub struct PublicProbe { #[key(name = "Id")] pub id: i32 }
}
#[derive(Projection)]
#[projection(entity = inner::PublicProbe)]
struct View { id: i32 }
fn main() { let _ = Query::<inner::PublicProbe>::with_dialect("PublicProbe", SqlDialect::Postgres).Select::<View>(); }
