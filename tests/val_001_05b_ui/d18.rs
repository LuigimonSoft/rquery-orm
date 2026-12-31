use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "a", ends_with = "z", ends_with = "z", starts_with = "a")]
    v: String,
}
fn main() {}
