use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("a"), one_of("b"), error_one_of, error_one_of("x"))]
    status: String,
}
fn main() {}
