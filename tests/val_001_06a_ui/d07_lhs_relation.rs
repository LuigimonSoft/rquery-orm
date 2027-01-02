use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[relation(foreign_key = "id", table = "Other")]
    #[column(equal_to_field = "rhs")]
    value: Option<String>,
    rhs: String,
}
fn main() {}
