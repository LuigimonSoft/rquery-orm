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
    #[table(name = "PrivateProbe")]
    pub struct PrivateProbe { #[key(name = "Id")] pub id: i32, hidden: String }
}
#[derive(Projection)]
#[projection(entity = inner::PrivateProbe)]
struct View { hidden: String }
fn main() {}
