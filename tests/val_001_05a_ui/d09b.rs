use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("a"), error_one_of = "x")]
    #[column(error_one_of = "y")]
    status: String,
}
fn main() {}
