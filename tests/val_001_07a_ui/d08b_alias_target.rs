use rquery_orm::Entity;
type Text = String;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(required_when = "enabled")]
    value: Text,
    enabled: bool,
}
fn main() {}
