use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "x")]
    #[relation(foreign_key = "id", table = "Users")]
    v: String,
}
fn main() {}
