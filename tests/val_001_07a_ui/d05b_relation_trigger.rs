use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(required_when = "enabled")]
    value: String,
    #[relation(foreign_key = "id", table = "Users")]
    enabled: bool,
}
fn main() {}
