use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("a"), error_one_of = "x", error_one_of = "y", one_of("b"))]
    status: String,
}
fn main() {}
