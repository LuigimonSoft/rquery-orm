use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(ends_with = "x", ends_with = "x")]
    v: String,
}
fn main() {}
