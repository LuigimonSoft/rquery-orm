use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "x", error_starts_with = "a")]
    #[column(error_starts_with = "b")]
    v: String,
}
fn main() {}
