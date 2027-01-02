use rquery_orm::Entity;
type Flag = bool;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(required_when = "enabled")]
    value: String,
    enabled: Flag,
}
fn main() {}
