use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[relation(foreign_key = "id", table = "Related")]
    #[column(error_one_of = "x")]
    status: i32,
}
fn main() {}
