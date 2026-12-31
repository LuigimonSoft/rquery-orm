use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "x", error_starts_with = 1)]
    v: String,
}
fn main() {}
