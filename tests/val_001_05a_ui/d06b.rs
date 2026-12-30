use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("\u{e9}", "\u{00e9}"))]
    status: String,
}
fn main() {}
