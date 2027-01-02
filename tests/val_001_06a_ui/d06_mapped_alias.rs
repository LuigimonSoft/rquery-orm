use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(greater_than_field = "Mapped")]
    value: i32,
    #[column(name = "Mapped")]
    rhs: i32,
}
fn main() {}
