use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(not_equal_to_field = "rhs", error_not_equal_to_field = "A", error_not_equal_to_field = "B")]
    value: i32,
    rhs: i32,
}
fn main() {}
