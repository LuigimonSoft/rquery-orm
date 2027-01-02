use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(required_when = "enabled")]
    #[relation(foreign_key = "id", table = "Users")]
    value: String,
    enabled: bool,
}
fn main() {}
