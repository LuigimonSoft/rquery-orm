use rquery_orm::Entity;
use uuid::Uuid;
fn accepts(_: &Uuid) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(custom = "accepts")]
    value: Uuid,
}
fn main() {}
