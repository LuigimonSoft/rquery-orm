use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(less_than_or_equal_field = "self::rhs")]
    value: i32,
    rhs: i32,
}
fn main() {}
