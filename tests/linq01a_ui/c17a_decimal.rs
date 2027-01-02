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
#[derive(Entity, Debug)]
#[table(name = "DecimalProbe", sqlite)]
struct DecimalProbe { #[key(name = "Id")] id: i32, amount: rust_decimal::Decimal }
#[derive(Projection)]
#[projection(entity = DecimalProbe)]
struct View { amount: rust_decimal::Decimal }
fn main() {}
