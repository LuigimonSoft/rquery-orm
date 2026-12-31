use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_ends_with = "a", error_contains = "b")]
    v: String,
}
fn main() {}
