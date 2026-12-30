use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_one_of, one_of = "x", one_of, one_of("a"))]
    status: String,
}
fn main() {}
