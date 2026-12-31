use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(ends_with = "x", error_ends_with = "a")]
    #[column(error_ends_with = "b")]
    v: String,
}
fn main() {}
