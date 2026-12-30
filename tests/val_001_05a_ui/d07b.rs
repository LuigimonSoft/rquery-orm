use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("a"))]
    #[column(one_of("b"))]
    status: String,
}
fn main() {}
