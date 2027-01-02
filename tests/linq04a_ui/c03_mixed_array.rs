use rquery_orm::{Entity, Query, SqlDialect, order_columns, col};
use rquery_orm::query::{OrderColumn, OrderColumns};
#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "Id")] id: i32,
    name: String,
}
#[derive(Entity, Debug)]
#[table(name = "Other")]
struct Other { #[key(name = "Id")] id: i32 }
fn main() { let _ = Query::<Employee>::with_dialect("Employees", SqlDialect::Sqlite).OrderByAsc([Employee::columns().id, Other::columns().id]); }
