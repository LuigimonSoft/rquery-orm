use rquery_orm::Entity;
fn accepts(_: &str) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_custom = "Rejected")]
    value: String,
}
fn main() {}
