use rquery_orm::Entity;
fn accepts(_: &Option<String>) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(custom = "accepts")]
    value: Option<String>,
}
fn main() {}
