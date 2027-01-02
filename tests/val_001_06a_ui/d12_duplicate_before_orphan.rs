use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_greater_than_field = "A", equal_to_field = "rhs", equal_to_field = "rhs")]
    value: i32,
    rhs: i32,
}
fn main() {}
