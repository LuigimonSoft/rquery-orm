use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_one_of)]
    status: String,
    #[column(one_of)]
    other: String,
}
fn main() {}
