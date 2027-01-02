use rquery_orm::{Entity, Query, SqlDialect, order_columns, col};
use rquery_orm::query::{OrderColumn, OrderColumns};
#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "Id")] id: i32,
    name: String,
}
mod inner {
    use super::*;
    #[derive(Entity, Debug)]
    #[table(name = "Inner")]
    pub struct Inner { #[key(name = "Id")] pub id: i32, hidden: String }
}
fn main() { let _ = inner::Inner::columns().hidden; }
