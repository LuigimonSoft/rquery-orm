use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_greater_than_field = true, not_equal_to_field = true)]
    value: i32,
    rhs: i32,
}
fn main() {}
