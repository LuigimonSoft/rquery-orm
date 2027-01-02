use rquery_orm::Entity;
unsafe fn accepts(_: &str) -> bool { true }
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(custom = "accepts")]
    value: String,
}
fn main() {}
