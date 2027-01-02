use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(required, required_when = "enabled" | "other")]
    value: String,
    enabled: bool,
}
fn main() {}
