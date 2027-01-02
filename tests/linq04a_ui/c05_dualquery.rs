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
fn main() {
    let q = rquery_orm::DualQuery::<Employee, Other>::with_dialect(SqlDialect::Sqlite);
    let _ = q.OrderByAsc(Employee::columns().id);
}
