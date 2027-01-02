use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than_field = "rhs", greater_than_field = "rhs", equal_to_field = true)]
    value: i32,
    rhs: i32,
}
fn main() {}
