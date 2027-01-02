use rquery_orm::Entity;
type Text = String;
fn accepts(_: &str) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(custom = "accepts")]
    value: Text,
}
fn main() {}
