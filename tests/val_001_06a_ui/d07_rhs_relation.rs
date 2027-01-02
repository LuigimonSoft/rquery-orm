use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(equal_to_field = "rhs")]
    value: String,
    #[relation(foreign_key = "id", table = "Other")]
    rhs: Option<String>,
}
fn main() {}
