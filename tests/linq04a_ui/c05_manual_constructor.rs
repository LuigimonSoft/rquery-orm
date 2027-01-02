use rquery_orm::{Entity, Query, SqlDialect, order_columns, col};
use rquery_orm::query::{OrderColumn, OrderColumns};
#[derive(Entity, Debug)]
#[table(name = "Employees")]
struct Employee {
    #[key(name = "Id")] id: i32,
    name: String,
}
fn main() {
    let _ = OrderColumn::<Employee> { column: "Id", _t: std::marker::PhantomData };
}
