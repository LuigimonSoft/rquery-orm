use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[relation(foreign_key = "id", table = "Related")]
    #[column(one_of("a"))]
    status: String,
}
fn main() {}
