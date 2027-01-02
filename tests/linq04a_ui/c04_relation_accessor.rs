use rquery_orm::{Entity, Query, SqlDialect, order_columns, col};
use rquery_orm::query::{OrderColumn, OrderColumns};
#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "Id")] id: i32,
    name: String,
}
#[derive(Entity, Debug)]
#[table(name = "Relation")]
struct Relation {
    #[key(name = "Id")] id: i32,
    #[relation(foreign_key = "id", table = "Other")]
    related: Option<String>,
}
fn main() { let _ = Relation::columns().related; }
