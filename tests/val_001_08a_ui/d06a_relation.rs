use rquery_orm::Entity;
fn accepts(_: &str) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(custom = "accepts")]
    #[relation(foreign_key = "id", table = "Users")]
    value: String,
}
fn main() {}
